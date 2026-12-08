"""Server.lic issuance parity and authorization boundaries in an isolated MySQL DB."""
import base64,concurrent.futures,importlib.util,json,os,time,uuid
from pathlib import Path
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
spec=importlib.util.spec_from_file_location('regression',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
key=Ed25519PublicKey.from_public_bytes(base64.b64decode('OW/EBFolccAAyW09ajnzqqZPc450/2a6n/N26UoyiZk='))
def verify(value):
    value=dict(value);signature=base64.b64decode(value.pop('signature'))
    key.verify(signature,json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode());return value
os.environ['HVIDEO_ISSUER_KEY_FILE']='/opt/license-server/secrets/server-license.key'
r.setup()
try:
    r.start();r.tests()
    admin=r.login()['access_token'];agent=r.login('agent-a')['access_token']
    base='/api/admin/server-licenses';machine='AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222'
    r.call('GET',base,expected=401,raw=True);r.call('POST',base,{},agent,403)
    r.call('GET',base,token=agent,expected=403)
    registry='/api/admin/server-registrations'
    r.call('GET',registry,expected=401,raw=True);r.call('GET',registry,token=agent,expected=403)
    assert r.call('GET',registry,token=admin)['data']==[]
    now=int(time.time());rights=dict(modules=['TV','投屏','霸屏','fusion','effects','scene','cave','stage','vod'],enabled_layers=[2,10,31],input_channel_count=2,usage_mode='rent')
    grant=dict(machineCode=machine,issuedAt=now,expiresAt=now+86400,venueName='授权隔离测试',contact='测试',phone='000',address='测试地址',terminalLimit=20,license=rights,cloudUpdate=dict(enabled=True,expiresAt=now+3600))
    body=dict(requestId=str(uuid.uuid4()),input=grant)
    r.call('POST','/api/server-license/resolve',dict(machineCode='bad',nonce=str(uuid.uuid4())),expected=400)
    assert r.call('GET',registry,token=admin)['data']==[]
    nonce=str(uuid.uuid4());resolved=r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=nonce))['data']
    assert verify(resolved)['content'] is None and resolved['nonce']==nonce
    registered=r.call('GET',registry,token=admin)['data']
    assert len(registered)==1 and registered[0]['machineCode']==machine and registered[0]['online']
    assert registered[0]['storage'] is None and registered[0]['storageReportedAt'] is None
    storage={'disks':[{'mountPoint':'C:/','totalBytes':500*1024**3,'availableBytes':100*1024**3},{'mountPoint':'D:/','totalBytes':2000*1024**3,'availableBytes':8*1024**3}],'updateDirectory':'D:/歌曲更新','updateAvailableBytes':8*1024**3}
    r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=str(uuid.uuid4()),storage=storage))
    row=r.call('GET',registry,token=admin)['data'][0];assert row['storage']==storage and row['storageReportedAt']>=now
    original_time=row['storageReportedAt']
    for bad in [dict(storage,disks=[dict(storage['disks'][0],availableBytes=900*1024**3)]),dict(storage,disks=storage['disks']*33),dict(storage,updateDirectory='x'*2049),dict(storage,unexpected=True),dict(storage,disks=[dict(storage['disks'][0],availableBytes=-1)]),dict(storage,disks=[storage['disks'][0]]*2)]:
        r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=str(uuid.uuid4()),storage=bad),expected=400)
    assert r.call('GET',registry,token=admin)['data'][0]['storage']==storage
    # Old clients or temporarily failed disk sampling must not erase the last snapshot.
    r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=str(uuid.uuid4())))
    row=r.call('GET',registry,token=admin)['data'][0];assert row['storage']==storage and row['storageReportedAt']==original_time
    updated={**storage,'updateAvailableBytes':70*1024**3,'disks':[storage['disks'][0]]}
    r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=str(uuid.uuid4()),storage=updated))
    assert r.call('GET',registry,token=admin)['data'][0]['storage']==updated
    r.ok('disk telemetry before authorization, capacity validation, removed-volume replacement, old-client preservation and independent snapshot time')
    first_seen=registered[0]['firstSeen']
    assert r.call('GET',base,token=admin)['data']==[]  # Reporting cannot create a grant.
    r.sql("UPDATE server_registrations SET last_seen=1")
    assert not r.call('GET',registry,token=admin)['data'][0]['online']
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
        list(executor.map(lambda _:r.call('POST','/api/server-license/resolve',dict(machineCode=machine.lower(),nonce=str(uuid.uuid4()))),range(2)))
    registered=r.call('GET',registry,token=admin)['data']
    assert len(registered)==1 and registered[0]['firstSeen']==first_seen and registered[0]['lastSeen']>=now and registered[0]['online']
    issued=r.call('POST',base,body,admin)['data'];payload=verify(json.loads(base64.b64decode(issued['content'])))
    claimed=verify(r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=str(uuid.uuid4())))['data'])
    assert claimed['content']==issued['content']
    assert len(r.call('GET',registry,token=admin)['data'])==1
    r.ok('startup ID reporting, pending without permissions, repeated/concurrent report deduplication, heartbeat and direct retrieval after admin grant')
    assert payload['product']=='hvideo-server' and payload['version']==2 and payload['machineCode']==machine
    assert payload['license']==rights and payload['cloudUpdate']==grant['cloudUpdate'] and payload['terminalLimit']==20
    assert r.call('POST',base,body,admin)['data']==issued
    conflict=json.loads(json.dumps(body));conflict['input']['terminalLimit']=21
    r.call('POST',base,conflict,admin,409)
    r.ok('admin-only signing, exact offline v2 contract, Ed25519 verification, idempotent retry and conflict rejection')
    for field,value in [('machineCode','AAAAA-BBB-CCCC-DDDD-EEEE-FFFF-1111-2222'),('terminalLimit',0),('expiresAt',now-1),('cloudUpdate',dict(enabled=True,expiresAt=now+86401)),('license',{**rights,'enabled_layers':[]}),('license',{**rights,'modules':['unexpected']}),('license',{**rights,'usage_mode':'other'})]:
        bad=json.loads(json.dumps(grant));bad[field]=value;r.call('POST',base,dict(requestId=str(uuid.uuid4()),input=bad),admin,400)
    renewal={**grant,'terminalLimit':30,'cloudUpdate':None,'license':{**rights,'modules':[m for m in rights['modules'] if m!='vod']}};renew_body=dict(requestId=str(uuid.uuid4()),input=renewal)
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
        results=list(executor.map(lambda _:r.call('POST',base,renew_body,admin)['data'],range(2)))
    assert results[0]==results[1]
    records=r.call('GET',base,token=admin)['data'];assert len(records)==2 and records[0]['terminalLimit']==30 and records[0]['sequence']>records[1]['sequence']
    assert r.call('GET',base+'/'+issued['licenseId']+'/file',token=admin)['data']==issued
    r.call('GET',base+'/'+issued['licenseId']+'/file',token=agent,expected=403)
    resolved=r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=nonce))['data']
    verified=verify(resolved);assert verified['machineCode']==machine and verified['nonce']==nonce
    assert verified['content']==results[0]['content']
    final=verify(json.loads(base64.b64decode(verified['content'])));assert 'cloudUpdate' not in final
    assert final['license']==renewal['license'] and 'vod' not in final['license']['modules']
    assert payload['license']==rights and 'vod' in payload['license']['modules']
    assert records[0]['license']==renewal['license'] and records[1]['license']==rights
    r.ok('all nine modules survive signing/export/resolve; removing VOD preserves other module/layer/channel/mode rights and immutable history')
    r.ok('invalid input denied, concurrent retry only one record, complete history/export and latest renewal resolution')
    # Latest expired cloud record remains explicit, rather than falling back to an older grant.
    fixture=Path(__file__).resolve().parents[1]/'tests/fixtures/cloud-update-expired.lic'
    content=fixture.read_text().strip()
    r.sql("INSERT INTO server_license_records (license_id,request_id,machine_code,input_json,content,created_by,created_at) VALUES ('expired-test','expired-test','"+machine+"','{}','"+content+"','test-admin',1)")
    resolved=verify(r.call('POST','/api/server-license/resolve',dict(machineCode=machine,nonce=str(uuid.uuid4())))['data']);assert resolved['content']==content
    r.ok('latest expired signed grant remains authoritative')
    Path('/opt/license-server/backups/server-auto-report-20260924/regression-result.json').write_text(json.dumps(dict(passed=r.passed),ensure_ascii=False,indent=2))
finally:
    r.clean()
