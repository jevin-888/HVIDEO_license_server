"""Player license.dat cloud issue/resolve/history/restore in disposable MySQL only."""
import base64, concurrent.futures, hashlib, hmac, importlib.util, json, os, time, uuid
from pathlib import Path
spec=importlib.util.spec_from_file_location('r',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
os.environ['HVIDEO_PLAYER_KEY_FILE']='/opt/license-server/secrets/player-license.key'
key=Path(os.environ['HVIDEO_PLAYER_KEY_FILE']).read_bytes().strip()
def verify(content):
    value=json.loads(base64.b64decode(content));signature=value.pop('signature')
    canonical=json.dumps(value,ensure_ascii=True,sort_keys=True,separators=(',',':'))
    assert hmac.compare_digest(signature,hmac.new(key,canonical.encode(),hashlib.sha256).hexdigest())
    return value
r.setup()
try:
    r.start()
    admin=r.login()['access_token']; agent=r.login('agent-a')['access_token']
    base='/api/admin/player-licenses'; resolve='/api/player-license/resolve?fingerprint=device-a-fp'
    r.call('GET',base,expected=401,raw=True);r.call('GET',base,token=agent,expected=403)
    r.call('POST',base,{},agent,403)
    assert r.call('GET',resolve)['data']['content'] is None
    r.call('GET','/api/player-license/resolve?fingerprint=unknown',expected=404)
    now=int(time.time())
    rights=['TV','投屏','霸屏','fusion','effects','scene','cave','stage','vod']
    body=dict(requestId=str(uuid.uuid4()),deviceFingerprint='device-a-fp',deviceSerial='device-a',supplierName='供应商',customerName='云端播放器测试',customerAddress='地址',customerContact='联系人',inputChannelCount=2,modules=rights,enabledLayers=[1,21,41,60,71],usageMode='rent',arrearsAmount=12.5,paymentQrUrl='https://test.invalid/qr.png',issueTime=now,expiryTime=now+86400)
    issued=r.call('POST',base,body,admin)['data']; payload=verify(issued['content'])
    assert payload['version']==2 and payload['device']==dict(fingerprint='device-a-fp',serial='device-a')
    assert payload['license']==dict(modules=rights,enabled_layers=body['enabledLayers'],input_channel_count=2,usage_mode='rent',arrears_amount=12.5,payment_qr_url=body['paymentQrUrl'])
    assert r.call('POST',base,body,admin)['data']==issued
    r.call('POST','/api/device/register',dict(version=1,export_time=now,device=dict(
        model='hw81',serial='device-a',cpu_serial='',storage_serial='',mac='',
        fingerprint='device-a-fp',license_content=issued['content'],license_source='cloud')))
    assert r.call('POST',base,body,admin)['data']==issued
    assert r.sql('SELECT COUNT(*) FROM player_license_records').strip()=='1'
    assert r.sql('SELECT COUNT(*) FROM player_license_sync_records').strip()=='0'
    r.ok('device acknowledgement preserves exact cloud license and retry request ID')
    r.call('POST',base,{**body,'customerName':'other'},admin,409)
    for field,value in [('inputChannelCount',-1),('issueTime',now+3600),('modules',['unknown']),('modules',['vod','vod']),('enabledLayers',[]),('expiryTime',now-1),('deviceFingerprint','unknown')]:
        r.call('POST',base,{**body,'requestId':str(uuid.uuid4()),field:value},admin,400)
    assert r.call('GET',resolve)['data']['content']==issued['content']
    assert r.call('GET',base+'/'+issued['licenseId']+'/file',token=admin)['data']==issued
    r.call('GET',base+'/'+issued['licenseId']+'/file',token=agent,expected=403)
    r.ok('admin boundaries, input validation, exact v2 HMAC contract, optional rights, issue/download/resolve parity')
    renewal={**body,'requestId':str(uuid.uuid4()),'modules':rights[:-1],'expiryTime':now+172800}
    r.sql("CREATE TRIGGER fail_license_cleanup BEFORE DELETE ON player_license_records FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='isolated rollback test'")
    try:
        r.call('POST',base,renewal,admin,500)
        assert r.call('GET',base,token=admin)['data'][0]['licenseId']==issued['licenseId']
        assert r.sql('SELECT COUNT(*) FROM player_license_records').strip()=='1'
        assert r.call('POST',base,body,admin)['data']==issued
    finally:
        r.sql('DROP TRIGGER fail_license_cleanup')
    r.ok('cleanup failure rolls back entire issuance and preserves previous grant and request ID')
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as ex:
        results=list(ex.map(lambda _:r.call('POST',base,renewal,admin)['data'],range(2)))
    assert results[0]==results[1]
    final=verify(r.call('GET',resolve)['data']['content'])
    assert final['license']=={**payload['license'],'modules':rights[:-1]}
    history=r.call('GET',base,token=admin)['data']
    assert len(history)==1 and history[0]['license']['modules']==rights[:-1]
    r.call('GET',base+'/'+issued['licenseId']+'/file',token=admin,expected=404)
    r.ok('concurrent retry deduplication, old-record removal, VOD-only renewal and latest-record view')
    backup=r.call('GET','/api/admin/backup',token=admin,raw=True)
    assert b'INSERT INTO player_license_records' in backup
    r.sql('DELETE FROM player_license_records')
    r.call('POST','/api/admin/restore',backup,admin)
    admin=r.login()['access_token']
    assert r.call('GET',base,token=admin)['data']==history
    assert r.call('GET',resolve)['data']['content']==results[0]['content']
    r.ok('transactional backup/restore preserves only the latest signed content and request ID')
    # Export one isolated proof for the actual production C++ verifier; never a live grant.
    out=Path('/opt/license-server/backups/player-cloud-20261017')
    (out/'isolated-player-proof.dat').write_text(issued['content'])
    (out/'regression-result.json').write_text(json.dumps(dict(passed=r.passed),ensure_ascii=False,indent=2))
finally:
    r.clean()
