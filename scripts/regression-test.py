#!/usr/bin/env python3
"""Isolated HTTP/MySQL regression suite; refuses the production database or port."""
import argparse
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import time
import urllib.request
import urllib.error

DB = 'license_regression_20260923'
USER = 'license_regression_20260923'
CONTAINER = 'license-server-regression-20260923'
ROOT = Path('/opt/license-server-testing-20260923')
BASE = 'http://127.0.0.1:18080'

def sql(query, database=DB):
    assert database in (DB, 'information_schema')
    return subprocess.check_output(['mysql','--batch','--raw','--skip-column-names',database,'-e',query],text=True)

def setup():
    import bcrypt
    if ROOT.exists() or sql("SELECT SCHEMA_NAME FROM SCHEMATA WHERE SCHEMA_NAME='"+DB+"'", 'information_schema').strip():
        raise RuntimeError('Test resources already exist; do not overwrite')
    ROOT.mkdir(mode=0o700)
    password = secrets.token_hex(24)
    login_password = secrets.token_hex(16)
    subprocess.run(['mysql','-e',f"CREATE DATABASE {DB} CHARACTER SET utf8mb4; CREATE USER '{USER}'@'%' IDENTIFIED BY '{password}'; GRANT ALL ON {DB}.* TO '{USER}'@'%';"],check=True)
    schema = subprocess.check_output(['mysqldump','--no-data','--skip-add-drop-table','--set-gtid-purged=OFF','license'])
    subprocess.run(['mysql',DB],input=schema,check=True)
    hashed = bcrypt.hashpw(login_password.encode(), bcrypt.gensalt(rounds=4)).decode()
    for uid, role in [('test-admin','admin'),('agent-a','agent'),('agent-b','agent'),('disabled-user','agent'),('reset-user','agent'),('delete-user','agent')]:
        sql(f"INSERT INTO users (id,username,password_hash,role,status,created_at,updated_at,monthly_quota,used_quota) VALUES ('{uid}','{uid}','{hashed}','{role}','active',1,1,100000000,0)")
    for uid, owner in [('device-a','agent-a'),('device-b','agent-b')]:
        sql(f"INSERT INTO devices (id,serial,fingerprint,model,source,agent_id,status,is_online,created_at,updated_at) VALUES ('{uid}','{uid}','{uid}-fp','hw81','manual','{owner}','active',0,1,1)")
    env = '\n'.join([f'DATABASE_URL=mysql://{USER}:{password}@host.docker.internal:3306/{DB}',
                     'JWT_SECRET='+secrets.token_hex(48),'SERVER_PORT=8080','SERVER_BASE_URL='+BASE,
                     'MATERIAL_STORAGE_DIR=/var/www/materials','RUST_LOG=warn'])+'\n'
    (ROOT/'server.env').write_text(env)
    (ROOT/'login-password').write_text(login_password)
    os.chmod(ROOT/'server.env',0o600)
    os.chmod(ROOT/'login-password',0o600)
    for name in ['materials','downloads','vod-updates']:
        (ROOT/name).mkdir()
    print('Prepared isolated database and fixtures:', DB)

def start():
    command=['docker','run','-d','--name',CONTAINER,'--add-host','host.docker.internal:host-gateway',
             '-p','127.0.0.1:18080:8080','--env-file',str(ROOT/'server.env')]
    for name in ['materials','downloads','vod-updates']:
        command += ['-v',str(ROOT/name)+':/var/www/'+name]
    if os.environ.get('HVIDEO_ISSUER_KEY_FILE'):
        command += ['-v', os.environ['HVIDEO_ISSUER_KEY_FILE']+':/run/secrets/server-license.key:ro']
    if os.environ.get('HVIDEO_PLAYER_KEY_FILE'):
        command += ['-v', os.environ['HVIDEO_PLAYER_KEY_FILE']+':/run/secrets/player-license.key:ro']
    command += [os.environ.get('HVIDEO_REGRESSION_IMAGE', 'license-server-license-server:latest')]
    subprocess.run(command,check=True,stdout=subprocess.DEVNULL)
    for _ in range(45):
        try:
            with urllib.request.urlopen(BASE+'/health',timeout=1) as r:
                if r.status==200: print('Isolated server healthy');return
        except (OSError,urllib.error.URLError): pass
        time.sleep(1)
    raise RuntimeError('Isolated server failed to start')

def clean():
    assert ROOT.resolve()==Path('/opt/license-server-testing-20260923')
    containers=subprocess.check_output(['docker','ps','-a','--format','{{.Names}}'],text=True).splitlines()
    if CONTAINER in containers:
        subprocess.run(['docker','rm','-f',CONTAINER],check=True,stdout=subprocess.DEVNULL)
    subprocess.run(['mysql','-e',f"DROP DATABASE IF EXISTS {DB}; DROP USER IF EXISTS '{USER}'@'%';"],check=True)
    if ROOT.exists():shutil.rmtree(ROOT)
    print('Removed isolated test container, database, user and files')

passed=[]
def call(method,path,data=None,token=None,expected=200,raw=False,headers=None):
    headers=dict(headers or {})
    if token:headers['Authorization']='Bearer '+token
    if data is not None and not isinstance(data,bytes):
        data=json.dumps(data).encode();headers['Content-Type']='application/json'
    req=urllib.request.Request(BASE+path,data=data,headers=headers,method=method)
    try:r=urllib.request.urlopen(req,timeout=20)
    except urllib.error.HTTPError as e:r=e
    content=r.read()
    assert r.status==expected,(method,path,r.status,expected,content[:200])
    if raw:return content
    if not content:return None
    try:return json.loads(content)
    except json.JSONDecodeError:return content.decode(errors='replace')

def login(name='test-admin'):
    return call('POST','/auth/login',{'username':name,'password':(ROOT/'login-password').read_text()})['data']

def ok(name):
    passed.append(name);print('PASS',name,flush=True)

def tests():
    for method,path in [('POST','/api/admin/versions'),('POST','/api/admin/apk-upload'),('DELETE','/api/materials/x'),
                        ('POST','/api/materials/upload'),('DELETE','/api/merchant-groups/x'),('POST','/api/config/device-models')]:
        call(method,path,{},expected=401,raw=True)
    ok('anonymous management requests rejected before body processing')
    adm=login();admin=adm['access_token'];a=login('agent-a')['access_token'];b=login('agent-b')['access_token']
    call('GET','/api/admin/versions',token=a,expected=403)
    call('GET','/api/admin/versions',token=adm['refresh_token'],expected=401,raw=True)
    ok('admin role and access/refresh token separation')
    race=login('agent-a')
    def refresh_once(_):
        req=urllib.request.Request(BASE+'/auth/refresh',data=json.dumps({'refresh_token':race['refresh_token']}).encode(),headers={'Content-Type':'application/json'},method='POST')
        try:
            with urllib.request.urlopen(req) as r:return r.status
        except urllib.error.HTTPError as e:return e.code
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
        assert sorted(executor.map(refresh_once,range(2)))==[200,401]
    old=login('agent-a');call('POST','/auth/logout',token=old['access_token'])
    call('POST','/auth/refresh',{'refresh_token':old['refresh_token']},expected=401)
    ok('single-use refresh rotation and logout revoke both token types')
    for name,method,path,body in [('disabled-user','PATCH','/api/admin/agent/disabled-user',{'status':'inactive'}),
                                   ('reset-user','POST','/api/admin/agent/reset-user/reset-password',{'password':secrets.token_hex(12)}),
                                   ('delete-user','DELETE','/api/admin/agent/delete-user',None)]:
        tokens=login(name);call(method,path,body,admin)
        call('GET','/api/agent/info',token=tokens['access_token'],expected=401)
        call('POST','/auth/refresh',{'refresh_token':tokens['refresh_token']},expected=401)
    ok('disable/delete/password reset invalidate sessions')
    ga=call('POST','/api/merchant-groups',{'group_name':'Group A','traffic_quota':100000000},a,201)['data']['id']
    call('PATCH','/api/admin/agent/agent-a',{'monthly_quota':-1},admin,400)
    call('POST','/api/merchant-groups',{'group_name':'Negative quota','traffic_quota':-1},a,400)
    gb=call('POST','/api/merchant-groups',{'group_name':'Group B','traffic_quota':100000000},b,201)['data']['id']
    call('POST',f'/api/merchant-groups/{ga}/devices',{'device_ids':['device-a']},a)
    call('POST',f'/api/merchant-groups/{gb}/devices',{'device_ids':['device-b']},b)
    call('POST',f'/api/merchant-groups/{ga}/devices',{'device_ids':['device-b']},a,403)
    pa=call('POST','/api/playlists',{'group_id':'','playlist_name':'A','layer_type':'background'},a,201)['id']
    call('POST','/api/devices/device-b/playlists',{'playlist_id':pa},a,403)
    call('POST',f'/api/merchant-groups/{gb}/playlists',{'playlist_id':pa},a,403)
    call('DELETE',f'/api/merchant-groups/{gb}',token=a,expected=403)
    ok('cross-agent group/device mutations forbidden')
    payload=b'test-media-content-1234'
    boundary='test-boundary-8f22'
    body=b'--'+boundary.encode()+b'\r\nContent-Disposition: form-data; name="file"; filename="regression.mp4"\r\nContent-Type: video/mp4\r\n\r\n'+payload+b'\r\n--'+boundary.encode()+b'--\r\n'
    upload=call('POST','/api/materials/upload',body,a,headers={'Content-Type':'multipart/form-data; boundary='+boundary})['data']
    assert upload['md5']==hashlib.md5(payload).hexdigest()
    sql("INSERT INTO material_categories (id,category_code,category_name,sort_order,is_active,created_at,updated_at) VALUES ('sync-category','common','通用素材',1,1,1,1)")
    metadata={'upload_token':upload['upload_token'],'name':'Test material','file_type':'video','category_id':'sync-category','device_models':['hw81'],'industry_tags':['KTV'],'layer_types':['background']}
    call('POST','/api/materials',metadata,b,403)
    mat=call('POST','/api/materials',metadata,a,201)['data']['id']
    call('POST','/api/materials',metadata,a,409,raw=True)
    call('POST',f'/api/admin/materials/{mat}/review',{'action':'approve'},admin)
    url=call('GET',f'/api/materials/{mat}/download-url',token=a)['data']['url']
    assert url.startswith(BASE+'/api/material-files/')
    assert call('GET',url[len(BASE):],raw=True)==payload
    assert call('GET',url[len(BASE):],raw=True,expected=206,headers={'Range':'bytes=0-3'})==payload[:4]
    call('GET',url[len(BASE):].split('?')[0]+'?token=invalid',expected=401,raw=True)
    call('DELETE',f'/api/materials/{mat}',token=b,expected=403)
    ok('local storage upload/hash/ownership/private URL/range download')
    query=call('GET','/api/materials?device_model=hw81&industry_tag=KTV&layer_type=background',token=a)
    assert mat in json.dumps(query)
    ok('combined material JSON filters execute against MySQL')
    call('POST',f'/api/playlists/{pa}/materials',{'material_ids':[mat]},a)
    call('POST','/api/devices/device-a/playlists',{'playlist_id':pa},a)
    sync=call('POST','/api/device/sync',{'fingerprint':'device-a-fp','current_playlists_version':{'background':9999999999999}})
    assert sync['full_snapshot'] and sync['playlists'][0]['playlist_id']==pa
    item=sync['playlists'][0]['materials'][0]
    assert item['category_id']=='sync-category' and item['category_name']=='通用素材'
    sql("UPDATE material_categories SET category_name='通用素材新名称' WHERE id='sync-category'")
    renamed=call('POST','/api/device/sync',{'fingerprint':'device-a-fp'})['playlists'][0]['materials'][0]
    assert renamed['category_id']=='sync-category' and renamed['category_name']=='通用素材新名称'
    sql(f"UPDATE materials SET category_id=NULL WHERE id='{mat}'")
    uncategorized=call('POST','/api/device/sync',{'fingerprint':'device-a-fp'})['playlists'][0]['materials'][0]
    assert uncategorized['category_id']=='' and uncategorized['category_name']==''
    ok('device sync preserves category identity, resolves current display name and supports uncategorized materials')
    report={'fingerprint':'device-a-fp','material_id':mat,'file_size':len(payload),'download_token':item['download_token']}
    call('POST','/api/device/report-download',dict(report,file_size=-1),expected=400,raw=True)
    call('POST','/api/device/report-download',dict(report,download_token='forged'),expected=401,raw=True)
    first=call('POST','/api/device/report-download',report)
    second=call('POST','/api/device/report-download',report)
    assert first==second and first['traffic_info']['device_used']==len(payload)
    stats=call('GET','/api/traffic/download-records?agent_id=agent-b',token=a)
    assert any(device['device_id']=='device-a' and device['download_count']==1 and device['downloaded_bytes']==len(payload) for device in stats['devices'])
    assert all(device['device_id']!='device-b' for device in stats['devices'])
    details=call('GET','/api/traffic/download-records?device_id=device-a&page=1&page_size=10',token=a)
    assert details['total']==1 and details['records'][0]['material_name']=='Test material'
    call('GET','/api/traffic/download-records?device_id=device-b',token=a,expected=200)
    denied=call('GET','/api/traffic/download-records?device_id=device-b',token=b)
    assert denied['total']==0 and not denied['records']
    ok('download flow statistics list per-device usage, paginate detail and enforce agent scope')
    call('PUT',f'/api/merchant-groups/{ga}/devices/device-a/traffic',{'traffic_quota':len(payload)},a)
    call('POST','/api/device/sync',{'fingerprint':'device-a-fp'},expected=403)
    call('PUT',f'/api/merchant-groups/{ga}/devices/device-a/traffic',{'traffic_quota':None},a)
    call('PATCH','/api/admin/agent/agent-a',{'monthly_quota':0},admin)
    call('PUT',f'/api/merchant-groups/{ga}/devices/device-a/traffic',{'traffic_quota':1000},a)
    call('PUT',f'/api/merchant-groups/{ga}/devices/device-a/traffic',{'traffic_quota':-1},a,400)
    pb=call('POST','/api/playlists',{'group_id':'','playlist_name':'Older B','layer_type':'background'},a,201)['id']
    sql(f"UPDATE playlists SET updated_at=1 WHERE id='{pb}'")
    call('POST','/api/devices/device-a/playlists',{'playlist_id':pb},a)
    sync=call('POST','/api/device/sync',{'fingerprint':'device-a-fp','current_playlists_version':{'background':9999999999999}})
    assert sync['playlists'][0]['playlist_id']==pb and sync['playlists'][0]['materials']==[]
    ok('signed accounting/idempotency/device quota/rebind full snapshot')
    for i in range(25):
        call('POST','/api/admin/versions',{'version_name':f'1.0.{i}','version_code':i+1,'hardware':'hw81','download_url':BASE+'/downloads/test.apk','md5':'0'*32},admin,201)
    page=call('GET','/api/admin/versions?page=2&page_size=10',token=admin)
    assert page['page']==2 and page['page_size']==10 and len(page['versions'])==10 and page['total']==25
    ok('version pagination on real records')
    before=sql('SELECT COUNT(*) FROM users').strip()
    call('POST','/api/admin/restore',b"TRUNCATE TABLE users;INSERT INTO users (invalid_column) VALUES ('x');",admin,400)
    assert sql('SELECT COUNT(*) FROM users').strip()==before
    sql("UPDATE users SET name='Hall;floor 1' WHERE id='agent-a'")
    backup=call('GET','/api/admin/backup',token=admin,raw=True)
    call('POST','/api/admin/restore',backup,admin)
    assert sql("SELECT name FROM users WHERE id='agent-a'").strip()=='Hall;floor 1'
    call('GET','/api/admin/versions',token=admin,expected=401)
    login()
    ok('failed restore rolls back; semicolon backup restores; sessions revoked')
    (ROOT/'result.json').write_text(json.dumps({'passed':passed,'total':len(passed)},indent=2))
    print('ALL REGRESSION GROUPS PASSED:',len(passed))

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('action',choices=['setup','start','test','clean'])
    action=parser.parse_args().action
    globals()[{'test':'tests'}.get(action,action)]()
