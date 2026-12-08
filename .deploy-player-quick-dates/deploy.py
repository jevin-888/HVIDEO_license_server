import fcntl,hashlib,json,os,subprocess,time,urllib.request,urllib.error
from pathlib import Path
from preflight import activity,config_matches
R=Path('/opt/license-server')
B=R/'backups/player-quick-dates-20261025'
C='license-server-license-server-1'
TAG='license-server:player-license-quick-dates-20261025'
EXPECTED='sha256:54ddbeb02a0646c023f021effec1fd73d7bec32288f45faf5b39fd73c596bbb1'
OLD='sha256:d7cb424310dcdcefb15b21490f6fc71826e61701ab235610c684b4d0f0caf475'
CHANGED=['src/player-license-ui/'+s for s in ['panel.html','app.js','main.css']]
def out(args):return subprocess.check_output(args,text=True).strip()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def health():
    try:
        with urllib.request.urlopen('http://127.0.0.1:8080/health',timeout=3) as r:return r.status==200
    except OSError:return False
def idle():
    a=activity()
    counts=out(['mysql','-N','-B','license','-e','SELECT COUNT(*),COALESCE(SUM(received<>file_size),0),COALESCE(SUM(updated_at>UNIX_TIMESTAMP()-300),0) FROM vod_upload_sessions'])
    a['upload_sessions'],a['unfinished_upload_sessions'],a['recent_upload_sessions']=map(int,counts.split())
    assert a['idle'] and a['unfinished_upload_sessions']==0 and a['recent_upload_sessions']==0,'Activity detected; defer deployment'
    return a
def baseline():
    expected=json.loads((B/'source-before-sha256.json').read_text())
    assert all(sha(R/p)==h for p,h in expected.items()),'Production source drift'
    expected=json.loads((B/'candidate-source-sha256.json').read_text())
    assert all(sha(B/'build'/p)==h for p,h in expected.items()),'Candidate source drift'
    assert all(config_matches().values()),'Compose differs from running configuration'
    assert out(['docker','inspect',C,'--format','{{.Image}}'])==OLD,'Running image changed'
    assert out(['docker','image','inspect',TAG,'--format','{{.Id}}'])==EXPECTED,'Candidate tag changed'
def main():
    os.umask(0o077)
    lock=open('/run/lock/license-server-deploy.lock','w')
    fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
    assert len(json.loads((B/'server-regression-result.json').read_text())['passed'])==16
    assert len(json.loads((B/'verification/regression-result.json').read_text())['passed'])==3
    assert (B/'ui-passed.txt').read_text().strip()==sha(B/'candidate-admin.html')
    assert 'test result: ok. 19 passed; 0 failed; 4 ignored' in (B/'build.log').read_text()
    baseline();first=idle();assert health()
    before={p:(R/p).read_bytes() for p in CHANGED}
    config={p:(R/p).read_bytes() for p in ['docker-compose.host-mysql.yml','.env.host-mysql']}
    for p,data in config.items():(B/(p+'.before')).write_bytes(data)
    (B/'image-before.txt').write_text(OLD+'\n')
    subprocess.run(['docker','tag',OLD,'license-server:before-player-quick-dates-20261025'],check=True)
    with (B/'database-before.sql').open('wb') as f:
        subprocess.run(['mysqldump','--single-transaction','--skip-lock-tables','--set-gtid-purged=OFF','license'],stdout=f,check=True)
    time.sleep(10)
    baseline();last=idle()
    assert first['vod_file_summary']==last['vod_file_summary'] and first['latest_received_at']==last['latest_received_at'],'Activity during backup'
    assert all((R/p).read_bytes()==data for p,data in config.items()),'Configuration drift'
    override=R/'.player-quick-dates-20261025.yml'
    assert not override.exists()
    def switch(image):
        override.write_text('services:\n  license-server:\n    image: '+image+'\n')
        subprocess.run(['docker','compose','-f',str(R/'docker-compose.host-mysql.yml'),'-f',str(override),'--env-file',str(R/'.env.host-mysql'),'up','-d','--no-deps','--no-build','--pull','never','license-server'],check=True,stdout=subprocess.DEVNULL)
    def healthy():
        for _ in range(30):
            if health():return True
            time.sleep(1)
        return False
    print('BACKUP_COMPLETE_AND_IDLE',json.dumps(last),flush=True)
    try:
        switch(EXPECTED)
        assert healthy(),'Health failed'
        assert out(['docker','inspect',C,'--format','{{.Image}}'])==EXPECTED
        with urllib.request.urlopen('http://127.0.0.1:8080/admin',timeout=10) as response:
            assert response.status==200
            assert response.read()==(B/'candidate-admin.html').read_bytes(),'Live page differs from tested page'
        for path in ['/api/admin/player-licenses','/api/admin/server-licenses']:
            try:
                urllib.request.urlopen('http://127.0.0.1:8080'+path,timeout=5)
                raise RuntimeError('Anonymous authorization bypass')
            except urllib.error.HTTPError as error:assert error.code==401
        assert all(config_matches().values()),'Runtime configuration drift'
        after=activity()
        assert after['vod_file_summary']==last['vod_file_summary'],'VOD data changed'
        for p in CHANGED:(R/p).write_bytes((B/'build'/p).read_bytes())
        result=dict(image=EXPECTED,previous=OLD,health=200,admin=200,admin_matches_tested=True,anonymous_auth=401,idle_before=last,vod_after=after['vod_file_summary'],deployed_at_utc=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()))
        (B/'deployment.json').write_text(json.dumps(result,indent=2));print(json.dumps(result),flush=True)
    except Exception:
        switch(OLD)
        for p,data in before.items():(R/p).write_bytes(data)
        print('ROLLED_BACK health='+str(healthy()),flush=True)
        raise
    finally:override.unlink(missing_ok=True)
if __name__=='__main__':main()
