"""Device import -> admin list/download/resolve; disposable MySQL only."""
import base64
import hashlib
import hmac
import importlib.util
import json
import os
from pathlib import Path
import time
import uuid

spec = importlib.util.spec_from_file_location('r', Path(__file__).with_name('regression-test.py'))
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
os.environ['HVIDEO_PLAYER_KEY_FILE'] = '/opt/license-server/secrets/player-license.key'
key = Path(os.environ['HVIDEO_PLAYER_KEY_FILE']).read_bytes().strip()

def signed(payload, raw=False):
    payload = {**payload}
    canonical = json.dumps(payload, sort_keys=True, separators=(',', ':'), ensure_ascii=True)
    payload['signature'] = hmac.new(key, canonical.encode(), hashlib.sha256).hexdigest()
    text = json.dumps(payload, separators=(',', ':'), ensure_ascii=True)
    return text if raw else base64.b64encode(text.encode()).decode()

r.setup()
try:
    r.start()
    admin = r.login()['access_token']
    a = r.login('agent-a')['access_token']
    b = r.login('agent-b')['access_token']
    base = '/api/admin/player-licenses'
    for agent in ['agent-a', 'agent-b']:
        r.call('PATCH', '/api/admin/agent/'+agent,
               {'player_license_permission': {'enabled': True}}, admin)
    now = int(time.time())
    issue = dict(requestId=str(uuid.uuid4()), deviceFingerprint='device-a-fp',
                 deviceSerial='device-a', customerName='Old cloud record', modules=['TV'],
                 enabledLayers=[1], usageMode='buyout', issueTime=now, expiryTime=now+86400)
    old = r.call('POST', base, issue, admin)['data']
    payload = dict(version=2, device={'fingerprint': 'device-a-fp'},
                   customer={'name': 'Updated local customer'}, supplier={'name': 'Test supplier'},
                   license={'modules': ['TV', 'vod'], 'enabled_layers': [1, 10, 60],
                            'input_channel_count': 1, 'usage_mode': 'buyout'},
                   validity={'issue_time': now, 'expiry_time': now+172800})
    content = signed(payload)
    def report(content, expected=200):
        return r.call('POST', '/api/device/register', {
            'version': 1, 'export_time': now,
            'device': dict(model='hw81', serial='device-a', cpu_serial='', storage_serial='',
                           mac='', fingerprint='device-a-fp', license_content=content,
                           license_source='local')}, expected=expected)
    def history(token=admin):
        return r.call('GET', base, token=token)['data']
    resolve = '/api/player-license/resolve?fingerprint=device-a-fp'
    r.sql("CREATE TRIGGER fail_sync_cleanup BEFORE DELETE ON player_license_records FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='isolated sync rollback test'")
    try:
        report(content, expected=500)
        assert history()[0]['licenseId'] == old['licenseId']
        assert r.sql('SELECT COUNT(*) FROM player_license_sync_records').strip() == '0'
    finally:
        r.sql('DROP TRIGGER fail_sync_cleanup')
    r.ok('failed device replacement rolls back sync snapshot and preserves previous cloud authorization')
    report(content)
    rows = history()
    assert len(rows) == 1
    current = next(row for row in rows if row['isCurrent'])
    sync_id = 'sync-'+hashlib.sha256(content.encode()).hexdigest()
    assert current['licenseId'] == sync_id and current['source'] == 'device'
    assert current['deviceSerial'] == 'device-a'  # registration fallback
    assert current['license'] == payload['license'] and current['validity'] == payload['validity']
    assert 'signature' not in current and 'content' not in current
    assert r.call('GET', base+'/'+sync_id+'/file', token=a)['data']['content'] == content
    assert r.call('GET', resolve)['data']['content'] == content
    assert history(a) == rows and history(b) == []
    r.call('GET', base+'/'+sync_id+'/file', token=b, expected=403)
    r.call('GET', base+'/'+sync_id+'/file', expected=401, raw=True)
    r.call('GET', base+'/'+old['licenseId']+'/file', token=admin, expected=404)
    r.ok('signed upload, admin and owner visibility, serial fallback, exact download/resolve and latest-record view')
    report(content)
    assert len(history()) == 1 and next(x for x in history() if x['isCurrent'])['licenseId'] == sync_id
    # Both raw JSON and base64 license encodings are accepted and shown.
    replacement = signed({**payload, 'customer': {'name': '<img src=x onerror=alert(1)>'}}, raw=True)
    report(replacement)
    current = next(x for x in history() if x['isCurrent'])
    assert current['customer']['name'].startswith('<img')
    r.call('GET', base+'/'+sync_id+'/file', token=a, expected=404)
    assert r.call('GET', base+'/'+current['licenseId']+'/file', token=a)['data']['content'] == replacement
    assert r.call('GET', resolve)['data']['content'] == replacement
    r.call('GET', base+'/sync-invalid/file', token=admin, expected=404)
    r.ok('repeat upload deduplication, raw JSON decoding and stale snapshot download never returns new bytes')
    # A device report replaces the cloud record; changing its timestamp cannot
    # reveal the removed cloud authorization.
    r.sql("UPDATE player_license_sync_records SET updated_at=1")
    current = next(x for x in history() if x['isCurrent'])
    assert current['source'] == 'device'
    assert r.call('GET', resolve)['data']['content'] == replacement
    r.sql("UPDATE devices SET agent_id='agent-b' WHERE id='device-a'")
    assert history(a) == [] and len(history(b)) == 1
    r.call('GET', base+'/'+current['licenseId']+'/file', token=a, expected=403)
    r.call('PATCH', '/api/admin/agent/agent-b', {'player_license_permission': {'enabled': False}}, admin)
    r.call('GET', base, token=b, expected=403)
    r.call('GET', base+'/'+current['licenseId']+'/file', token=b, expected=403)
    r.ok('latest-only replacement, removed cloud download, ownership transfer and permission revocation')
    backup = r.call('GET', '/api/admin/backup', token=admin, raw=True)
    assert b'INSERT INTO player_license_sync_records' in backup
    r.sql('DELETE FROM player_license_sync_records')
    r.call('POST', '/api/admin/restore', backup, admin)
    admin = r.login()['access_token']
    assert next(x for x in history(admin) if x['isCurrent'])['source'] == 'device'
    assert r.call('GET', resolve)['data']['content'] == replacement
    r.ok('backup/restore preserves only the latest synchronized authorization and admin visibility')
    print('ALL PLAYER SYNC ADMIN REGRESSIONS PASSED:', len(r.passed))
finally:
    r.clean()
