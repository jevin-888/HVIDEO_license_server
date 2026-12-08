import base64, datetime, fcntl, gzip, hashlib, hmac, http.client, json, os
from pathlib import Path
import secrets, shutil, subprocess, sys, tarfile, time, urllib.error, urllib.request, uuid

ROOT=Path('/opt/license-server')
BACKUP=ROOT/'backups/app-version-targets-20261107'
TAG='license-server:app-version-targets-20261107'
CONTAINER='license-server-license-server-1'
TEST_CONTAINER='license-app-version-targets-test-20261107'
TEST_DB='license_app_targets_20261107'
TEST_USER='app_targets_20261107'
OPENER=urllib.request.build_opener(urllib.request.ProxyHandler({}))

def output(*args):
    return subprocess.check_output(args,text=True).strip()

def sql(query,db='license'):
    return output('mysql','-N','-B',db,'-e',query)

def container():
    return json.loads(output('docker','inspect',CONTAINER))[0]

def environment():
    return dict(x.split('=',1) for x in container()['Config']['Env'] if '=' in x)

def token(db):
    row=sql("SELECT u.id,u.username,u.role,s.id FROM auth_sessions s JOIN users u ON BINARY u.id=BINARY s.user_id WHERE u.role='admin' AND u.status='active' AND s.expires_at>UNIX_TIMESTAMP() AND s.credential_hash=SHA2(u.password_hash,256) ORDER BY s.expires_at DESC LIMIT 1",db)
    assert row,'No active admin session'
    actor,username,role,sid=row.split('\t')
    encode=lambda v:base64.urlsafe_b64encode(json.dumps(v,separators=(',',':')).encode()).rstrip(b'=')
    now=int(time.time())
    unsigned=encode(dict(alg='HS256',typ='JWT'))+b'.'+encode(dict(sub=actor,username=username,role=role,sid=sid,typ='access',jti=str(uuid.uuid4()),iat=now,exp=now+600))
    signature=base64.urlsafe_b64encode(hmac.new(environment()['JWT_SECRET'].encode(),unsigned,hashlib.sha256).digest()).rstrip(b'=')
    return (unsigned+b'.'+signature).decode()

def request(path,port=8080,auth=None,data=None,method=None,expected=200):
    headers={}
    if auth:headers['Authorization']='Bearer '+auth
    if data is not None:headers['Content-Type']='application/json';data=json.dumps(data).encode()
    req=urllib.request.Request('http://127.0.0.1:'+str(port)+path,data=data,headers=headers,method=method)
    try:
        with OPENER.open(req,timeout=30) as r:status,body=r.status,r.read()
    except urllib.error.HTTPError as e:status,body=e.code,e.read()
    assert status==expected,(path,status,body[:300])
    return body

def healthy(port):
    for _ in range(30):
        try:request('/health',port);return
        except (OSError,AssertionError):time.sleep(1)
    raise RuntimeError('Service health failed')

def upload(auth,filename,expected):
    path=BACKUP/'hsvj-engine-3.7.7-hw81.apk'
    boundary='apk-'+uuid.uuid4().hex
    pre=(f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="{filename}"\r\nContent-Type: application/vnd.android.package-archive\r\n\r\n').encode()
    post=f'\r\n--{boundary}--\r\n'.encode()
    conn=http.client.HTTPConnection('127.0.0.1',18087,timeout=120)
    try:
        conn.putrequest('POST','/api/admin/apk-upload')
        conn.putheader('Authorization','Bearer '+auth)
        conn.putheader('Content-Type','multipart/form-data; boundary='+boundary)
        conn.putheader('Content-Length',str(len(pre)+path.stat().st_size+len(post)))
        conn.endheaders();conn.send(pre)
        with path.open('rb') as f:
            while chunk:=f.read(1024*1024):conn.send(chunk)
        conn.send(post);r=conn.getresponse();body=r.read()
        assert r.status==expected,(r.status,body[:300])
        return json.loads(body)
    finally:conn.close()

def verify_readonly():
    auth=token('license')
    versions=json.loads(request('/api/admin/versions?page=1&page_size=20',auth=auth))
    assert isinstance(versions['versions'],list)
    for row in versions['versions']:
        assert all(key in row for key in ('target_scope','target_id','device_model'))
    for path in ['/api/admin/agents?page=1&page_size=500','/api/merchant-groups?page=1&page_size=500','/api/admin/devices?page=1&page_size=500','/api/config/all']:
        result=json.loads(request(path,auth=auth));assert result['code']==0,path
    columns=sql("SELECT COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA='license' AND TABLE_NAME='app_versions' AND COLUMN_NAME IN ('target_scope','target_id','device_model')").splitlines()
    assert set(columns)=={'target_scope','target_id','device_model'}
    html=request('/admin')
    for marker in ['app-version-target-scope','app-version-device-model','loadVersionTargetPages','uploadResult.version_code']:
        assert marker.encode() in html,marker
    (BACKUP/'live-admin.html').write_bytes(html)
    request('/api/admin/versions',expected=401)
    request('/api/admin/apk-upload',method='POST',expected=401)
    result=json.loads(request('/api/version/check',data={'current_version_code':2147483647,'hardware':'hw81'}))
    assert result['has_update'] is False
    state=container()
    assert state['State']['Running'] and state['RestartCount']==0
    return dict(healthHttp=200,adminHttp=200,managementAnonymousHttp=401,migrationColumns=sorted(columns),versionCount=versions['total'],adminSha256=hashlib.sha256(html).hexdigest(),image=state['Image'],restartCount=state['RestartCount'])

def isolated_test():
    assert sql("SELECT COUNT(*) FROM information_schema.SCHEMATA WHERE SCHEMA_NAME='"+TEST_DB+"'")=='0','Test database already exists'
    password=secrets.token_hex(24)
    sql(f"CREATE DATABASE {TEST_DB} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci; CREATE USER '{TEST_USER}'@'%' IDENTIFIED BY '{password}'; GRANT ALL PRIVILEGES ON {TEST_DB}.* TO '{TEST_USER}'@'%';")
    started=False
    try:
        with (BACKUP/'database-before.sql').open('rb') as f:subprocess.run(['mysql',TEST_DB],stdin=f,check=True)
        sql('DELETE FROM app_versions',TEST_DB)
        env=environment();env['DATABASE_URL']=f'mysql://{TEST_USER}:{password}@host.docker.internal:3306/{TEST_DB}?charset=utf8mb4'
        env['SERVER_BASE_URL']='http://127.0.0.1:18087'
        args=['docker','run','-d','--name',TEST_CONTAINER,'--add-host','host.docker.internal:host-gateway','-p','127.0.0.1:18087:8080']
        for key,value in env.items():args+=['-e',key+'='+value]
        for kind in ['downloads','materials','vod-updates']:
            directory=BACKUP/'isolated-media'/kind;directory.mkdir(parents=True)
            args+=['-v',str(directory)+':/var/www/'+kind]
        args+=['-v',str(ROOT/'secrets')+':/run/secrets:ro',TAG]
        subprocess.check_output(args);started=True;healthy(18087)
        auth=token(TEST_DB)
        metadata=upload(auth,'hsvj-engine-3.7.7-hw81.apk',200)
        assert metadata['success'] and metadata['version_name']=='3.7.7' and metadata['version_code']==2666 and metadata['hardware']=='hw81'
        assert metadata['sha256']==hashlib.sha256((BACKUP/'hsvj-engine-3.7.7-hw81.apk').read_bytes()).hexdigest()
        rejected=upload(auth,'hsvj-engine-0.0.1-hw81.apk',400)
        assert not rejected['success']
        assert len(list((BACKUP/'isolated-media/downloads').glob('*/*.apk')))==1
        row=sql("SELECT d.id,d.serial,COALESCE(d.model,''),d.agent_id,r.group_id FROM devices d JOIN device_group_relations r ON BINARY r.device_id=BINARY d.id JOIN users u ON BINARY u.id=BINARY d.agent_id WHERE u.role='agent' LIMIT 1",TEST_DB)
        assert row,'A grouped agent device is required'
        did,serial,model,aid,gid=row.split('\t')
        assert model,'Device must have a registered model'
        body={k:metadata[k] for k in ['version_name','version_code','hardware','download_url','file_size','md5','sha256']}
        body.update(target_scope='all',target_id=None,device_model=None,force_update=0)
        created=json.loads(request('/api/admin/versions',18087,auth,body,expected=201));assert created['success'];vid=created['id']
        assert json.loads(request('/api/admin/versions/'+vid+'/publish',18087,auth,method='POST'))['success']
        check=dict(current_version_code=2665,hardware='hw81',device_serial=serial,device_model=model)
        for scope,target in [('all',None),('agent',aid),('group',gid),('device',did)]:
            body.update(target_scope=scope,target_id=target,device_model=model)
            assert json.loads(request('/api/admin/versions/'+vid,18087,auth,body,method='PATCH'))['success']
            matched=json.loads(request('/api/version/check',18087,data=check));assert matched['has_update'],scope
            assert matched['target_scope']==scope and matched['device_model']==model
            if scope!='all':
                assert not json.loads(request('/api/version/check',18087,data=dict(current_version_code=2665,hardware='hw81',device_serial='no-such-test-device',device_model=model)))['has_update'],scope
            body['device_model']='__nonmatching_test_model__'
            request('/api/admin/versions/'+vid,18087,auth,body,method='PATCH')
            assert not json.loads(request('/api/version/check',18087,data=check))['has_update'],scope
        request('/api/admin/versions/'+vid,18087,auth,method='DELETE')
        assert json.loads(request('/api/admin/versions',18087,auth))['total']==0
        result=dict(realApkMetadata=True,filenameMismatchRejected=True,invalidUploadCleaned=True,allFourScopes=True,modelIntersection=True,wrongDeviceExcluded=True,crudLifecycle=True)
        (BACKUP/'isolated-test.json').write_text(json.dumps(result,indent=2)+'\n')
        (BACKUP/'tested-image.txt').write_text(output('docker','image','inspect',TAG,'--format','{{.Id}}')+'\n')
        print(json.dumps(result))
    finally:
        if started:
            with (BACKUP/'isolated-service.log').open('wb') as f:subprocess.run(['docker','logs',TEST_CONTAINER],stdout=f,stderr=subprocess.STDOUT)
            subprocess.run(['docker','rm','-f',TEST_CONTAINER],check=True,stdout=subprocess.DEVNULL)
        sql(f"DROP DATABASE IF EXISTS {TEST_DB}; DROP USER IF EXISTS '{TEST_USER}'@'%';")
        media=BACKUP/'isolated-media'
        if media.exists():shutil.rmtree(media)

def switch(image):
    override=ROOT/'docker-compose.release.yml'
    override.write_text('services:\n  license-server:\n    image: '+image+'\n')
    subprocess.run(['docker','compose','-f',str(ROOT/'docker-compose.host-mysql.yml'),'-f',str(override),'--env-file',str(ROOT/'.env.host-mysql'),'up','-d','--no-build','--pull','never'],cwd=ROOT,check=True)

def deploy():
    with (ROOT/'backups/app-version-targets-deployment.lock').open('w') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        old=(BACKUP/'image-before.txt').read_text().strip()
        assert container()['Image']==old,'Production image changed'
        candidate=output('docker','image','inspect',TAG,'--format','{{.Id}}')
        assert (BACKUP/'tested-image.txt').read_text().strip()==candidate
        with tarfile.open(BACKUP/'source-before.tgz','r:gz') as archive:
            for member in archive.getmembers():
                if member.isfile():assert hashlib.sha256((ROOT/member.name).read_bytes()).digest()==hashlib.sha256(archive.extractfile(member).read()).digest(),'Source changed: '+member.name
        assert sql('SELECT COUNT(*) FROM server_update_records WHERE status<>2')=='0','Unfinished updates'
        assert sql('SELECT COUNT(*) FROM vod_upload_sessions WHERE received<file_size')=='0','Unfinished uploads'
        assert not output('ss','-Htan','state','established','( sport = :8080 )'),'Active HTTP connections; retry when idle'
        for fd in Path('/proc/'+str(container()['State']['Pid'])+'/fd').iterdir():
            try:target=os.readlink(fd)
            except FileNotFoundError:continue
            assert not target.startswith(('/var/www/materials/','/var/www/downloads/','/var/www/vod-updates/')),'Open media file'
        with (BACKUP/'database-at-switch.sql').open('wb') as f:
            os.chmod(f.name,0o600);subprocess.run(['mysqldump','--single-transaction','--set-gtid-purged=OFF','license'],stdout=f,check=True)
        try:
            switch(TAG);healthy(8080)
            assert container()['Image']==candidate
            result=verify_readonly()
            stage=BACKUP/'build'
            for name in ['src','tests','scripts','docs']:
                subprocess.run(['rsync','-a','--delete',str(stage/name)+'/',str(ROOT/name)+'/'],check=True)
            for name in ['Cargo.toml','Cargo.lock','Dockerfile','.dockerignore','docker-compose.host-mysql.yml','docker-compose.yml','README.md','.env.example']:
                shutil.copy2(stage/name,ROOT/name)
            subprocess.run(['docker','tag',candidate,'license-server-license-server:latest'],check=True)
            result.update(previousImage=old,tag=TAG,deployedAt=datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=8))).isoformat())
            (BACKUP/'deployment.json').write_text(json.dumps(result,indent=2)+'\n')
            print(json.dumps(result))
        except Exception:
            switch('license-server:before-app-version-targets-20261107');healthy(8080)
            print('Restored previous production image',file=sys.stderr)
            raise

if __name__=='__main__':
    {'test':isolated_test,'deploy':deploy,'verify':lambda:print(json.dumps(verify_readonly()))}[sys.argv[1]]()
