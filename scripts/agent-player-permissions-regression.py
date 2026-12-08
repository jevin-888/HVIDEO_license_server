"""Delegated player signing boundaries; run with the disposable regression harness only."""
import base64, concurrent.futures, importlib.util, json, os, time, uuid
from pathlib import Path
spec=importlib.util.spec_from_file_location('r',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
os.environ['HVIDEO_PLAYER_KEY_FILE']='/opt/license-server/secrets/player-license.key'
r.setup()
try:
    r.start()
    admin=r.login()['access_token'];a=r.login('agent-a')['access_token'];b=r.login('agent-b')['access_token']
    base='/api/admin/player-licenses'
    def grant(agent,enabled):
        return r.call('PATCH','/api/admin/agent/'+agent,{'player_license_permission':{'enabled':enabled}},admin)
    def issue(fp='device-a-fp',modules=None,token=None,expected=200,**extra):
        now=int(time.time())
        body=dict(requestId=str(uuid.uuid4()),deviceFingerprint=fp,deviceSerial=fp.removesuffix('-fp'),customerName='代理商授权测试',modules=['TV','投屏','霸屏','fusion','effects','scene','cave','stage','vod'] if modules is None else modules,enabledLayers=[1,21],inputChannelCount=1,usageMode='buyout',arrearsAmount=0,issueTime=now,expiryTime=now+86400)
        body.update(extra)
        return body,r.call('POST',base,body,token or a,expected)
    assert r.call('GET','/api/agent/info',token=a)['data']['player_license_permission']=={'enabled':False}
    for method in ['GET','POST']:r.call(method,base,{} if method=='POST' else None,a,403)
    r.call('PATCH','/api/admin/agent/agent-a',{'player_license_permission':{'enabled':True}},a,403)
    assert r.call('GET','/api/agent/info',token=a)['data']['player_license_permission']['enabled'] is False
    r.ok('default deny; only admin edits; display toggle controls delegated access')
    grant('agent-a',True)
    assert r.call('GET','/api/agent/info',token=a)['data']['player_license_permission']=={'enabled':True}
    agents=r.call('GET','/api/admin/agents?page_size=100',token=admin)['data']['list']
    assert next(u for u in agents if u['id']=='agent-a')['player_license_permission']['enabled']
    r.call('PATCH','/api/admin/agent/agent-a',{'monthly_quota':12345},admin)
    assert r.call('GET','/api/agent/info',token=a)['data']['player_license_permission']['enabled']
    assert [d['fingerprint'] for d in r.call('GET','/api/agent/devices?serial=device-a',token=a)['data']['list']]==['device-a-fp']
    assert r.call('GET','/api/agent/devices?serial=device-b',token=a)['data']['list']==[]
    issued_body,issued=issue();issued=issued['data']
    payload=json.loads(base64.b64decode(issued['content']))
    assert payload['license']['modules']==['TV','投屏','霸屏','fusion','effects','scene','cave','stage','vod']
    assert r.call('POST',base,issued_body,a)['data']==issued
    assert r.call('GET',base+'/'+issued['licenseId']+'/file',token=a)['data']==issued
    _,other=issue('device-b-fp',token=admin)
    other=other['data']
    assert [x['licenseId'] for x in r.call('GET',base,token=a)['data']]==[issued['licenseId']]
    grant('agent-b',True)
    issue('device-b-fp',expected=403)
    r.call('GET',base+'/'+other['licenseId']+'/file',token=a,expected=403)
    r.call('GET',base+'/'+issued['licenseId']+'/file',token=b,expected=403)
    r.ok('own-device list/search/sign/download only; cross-agent access denied')
    issue(modules=['unknown'],expected=400)
    # A delegated agent can use every module once the player authorization display is enabled.
    _,powerful=issue(modules=['TV','vod'],token=admin)
    r.call('GET',base+'/'+powerful['data']['licenseId']+'/file',token=a)
    for path in ['/api/admin/devices','/api/admin/server-licenses','/api/admin/backup','/api/admin/agents']:
        r.call('GET',path,token=a,expected=403)
    r.call('POST','/api/admin/server-licenses',{},a,403)
    r.sql("INSERT INTO users (id,username,password_hash,role,status,created_at,updated_at,monthly_quota,used_quota) SELECT 'remote-test','remote-test',password_hash,'remote','active',1,1,0,0 FROM users WHERE id='agent-a'")
    r.sql("INSERT INTO agent_player_license_permissions (agent_id,enabled,modules_json,updated_at) VALUES ('remote-test',1,'[]',1)")
    remote=r.login('remote-test')['access_token'];r.call('GET',base,token=remote,expected=403)
    r.call('PATCH','/api/admin/agent/remote-test',{'player_license_permission':{'enabled':True}},admin,400)
    r.ok('module display does not alter the existing admin API boundary')
    retry={**issued_body,'requestId':str(uuid.uuid4()),'expiryTime':int(time.time())+172800}
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as ex:
        results=list(ex.map(lambda _:r.call('POST',base,retry,a)['data'],range(2)))
    assert results[0]==results[1]
    r.sql("UPDATE devices SET agent_id='agent-b' WHERE id='device-a'")
    assert r.call('GET',base,token=a)['data']==[]
    r.call('POST',base,retry,a,403)
    r.call('GET',base+'/'+results[0]['licenseId']+'/file',token=a,expected=403)
    r.sql("UPDATE devices SET agent_id='agent-a' WHERE id='device-a'")
    grant('agent-a',True)
    r.call('POST',base,retry,a)
    r.call('GET',base+'/'+issued['licenseId']+'/file',token=a,expected=404)
    r.call('GET',base+'/'+results[0]['licenseId']+'/file',token=a)
    grant('agent-a',False)
    r.call('GET',base,token=a,expected=403);r.call('POST',base,retry,a,403)
    r.call('GET',base+'/'+issued['licenseId']+'/file',token=a,expected=403)
    r.ok('concurrent idempotency; ownership transfer/revocation enforced on existing token and retry')
    grant('agent-a',True)
    backup=r.call('GET','/api/admin/backup',token=admin,raw=True)
    assert b'INSERT INTO agent_player_license_permissions ' in backup
    grant('agent-a',False)
    r.call('POST','/api/admin/restore',backup,admin)
    admin=r.login()['access_token'];a=r.login('agent-a')['access_token']
    assert r.call('GET','/api/agent/info',token=a)['data']['player_license_permission']=={'enabled':True}
    legacy=b'\n'.join(line for line in backup.splitlines() if b'agent_player_license_permissions' not in line)
    r.call('POST','/api/admin/restore',legacy,admin)
    admin=r.login()['access_token'];a=r.login('agent-a')['access_token']
    assert r.call('GET','/api/agent/info',token=a)['data']['player_license_permission']['enabled'] is False
    grant('agent-b',True)
    r.call('DELETE','/api/admin/agent/agent-b',token=admin)
    assert r.sql("SELECT COUNT(*) FROM agent_player_license_permissions WHERE agent_id='agent-b'").strip()=='0'
    r.ok('backup/restore roundtrip, legacy restore safely revokes delegation, deleted agent permission cleanup')
    if os.environ.get('HVIDEO_PERMISSION_RESULT'):
        Path(os.environ['HVIDEO_PERMISSION_RESULT']).write_text(json.dumps({'passed':r.passed},indent=2))
finally:
    r.clean()
