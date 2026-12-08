"""Exercise H.265 registration and downloads against an isolated database/container."""
import base64
import hashlib
import importlib.util
import json
import os
import time
import uuid
from pathlib import Path
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

spec = importlib.util.spec_from_file_location('regression', Path(__file__).with_name('regression-test.py'))
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
key = Ed25519PublicKey.from_public_bytes(base64.b64decode('OW/EBFolccAAyW09ajnzqqZPc450/2a6n/N26UoyiZk='))

def verify(value):
    data = dict(value)
    key.verify(base64.b64decode(data.pop('signature')), json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode())
    return data

os.environ['HVIDEO_ISSUER_KEY_FILE'] = '/opt/license-server/secrets/server-license.key'
r.setup()
try:
    r.start()
    r.tests()
    admin = r.login()['access_token']
    agent = r.login('agent-a')['access_token']
    base = '/api/admin/h265'
    machine = 'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222'
    body = dict(machineCode=machine, deviceName='软件测试电脑', appVersion='1.1.0', nonce=str(uuid.uuid4()))
    for method, path, data in [('GET', '/clients', None), ('PUT', '/clients/'+machine, {}), ('GET', '/releases', None), ('POST', '/releases', b''), ('PUT', '/releases/'+str(uuid.uuid4()), {})]:
        r.call(method, base+path, data, expected=401, raw=True)
        r.call(method, base+path, data, agent, 403, raw=True)
    r.ok('H265 management rejects anonymous and agent requests')
    r.call('POST', '/api/h265/resolve', {**body, 'machineCode':'bad'}, expected=400)
    r.call('POST', '/api/h265/resolve', {**body, 'extra':True}, expected=400)
    pending = verify(r.call('POST', '/api/h265/resolve', body)['data'])
    assert pending['status']=='pending' and pending['nonce']==body['nonce'] and pending['product']=='hvideo-h265'
    r.call('POST', '/api/h265/resolve', body)
    assert len(r.call('GET',base+'/clients',token=admin)['data'])==1
    grant = dict(customer='测试客户', note='隔离测试', enabled=True, expiresAt=0)
    r.call('PUT',base+'/clients/'+machine,grant,admin)
    active = verify(r.call('POST','/api/h265/resolve',body)['data'])
    assert active['status']=='active' and active['leaseUntil']-active['serverTime']==300
    expiry=int(time.time())+60
    r.call('PUT',base+'/clients/'+machine,{**grant,'expiresAt':expiry},admin)
    limited=verify(r.call('POST','/api/h265/resolve',body)['data'])
    assert limited['leaseUntil']==expiry
    r.sql("UPDATE h265_clients SET expires_at=1")
    assert verify(r.call('POST','/api/h265/resolve',body)['data'])['status']=='expired'
    r.call('PUT',base+'/clients/'+machine,{**grant,'enabled':False},admin)
    assert verify(r.call('POST','/api/h265/resolve',body)['data'])['status']=='pending'
    r.call('PUT',base+'/clients/'+machine,{**grant,'expiresAt':1},admin,400)
    assert int(r.sql('SELECT COUNT(*) FROM h265_license_events'))==3
    r.ok('signed pending/permanent/limited/expired/disabled responses, registration deduplication and audit')
    boundary='h265-regression-upload'
    payload=b'MZ'+b'\0'*58+(64).to_bytes(4,'little')+b'PE\0\0'+b'test-data'
    def upload(filename, content=payload, expected=200):
        data=('--'+boundary+'\r\nContent-Disposition: form-data; name="file"; filename="'+filename+'"\r\nContent-Type: application/octet-stream\r\n\r\n').encode()+content+('\r\n--'+boundary+'--\r\n').encode()
        return r.call('POST',base+'/releases?version=9.9.9&notes=test',data,admin,expected,headers={'Content-Type':'multipart/form-data; boundary='+boundary})
    upload('wrong.exe',expected=400)
    upload('hvideo-h265-9.9.9.exe',b'not-an-executable',400)
    release=upload('hvideo-h265-9.9.9.exe')['data']
    upload('hvideo-h265-9.9.9.exe',expected=409)
    files=list((r.ROOT/'materials'/'h265-software').rglob('*.exe'))
    assert len(files)==1, files
    rows=r.call('GET','/api/h265/releases')['data']
    assert len(rows)==1 and rows[0]['sha256']==hashlib.sha256(payload).hexdigest()
    url=rows[0]['downloadUrl']
    assert r.call('GET',url,raw=True)==payload
    assert r.call('GET',url,raw=True,expected=206,headers={'Range':'bytes=0-3'})==payload[:4]
    r.call('PUT',base+'/releases/'+release['id'],dict(published=False),admin)
    assert r.call('GET','/api/h265/releases')['data']==[]
    r.call('GET',url,expected=404,raw=True)
    assert len(r.call('GET',base+'/releases',token=admin)['data'])==1
    r.call('PUT',base+'/releases/'+release['id'],dict(published=True),admin)
    assert r.call('GET',url,raw=True)==payload
    assert 'H.265' in r.call('GET','/h265',raw=True).decode()
    r.ok('PE/name validation, duplicate cleanup, public list/download/range, unpublish and republish')
    Path('/opt/license-server/backups/h265-software-20260926/regression-result.json').write_text(json.dumps(dict(passed=r.passed),ensure_ascii=False,indent=2))
finally:
    r.clean()
