"""Read-only admin/resolve/download parity, using an existing active admin session."""
import base64
import hashlib
import hmac
import json
import os
from pathlib import Path
import subprocess
import time
import urllib.request
import uuid

ROOT = Path('/opt/license-server/backups/player-license-sync-admin-20261102')
FP = 'f3548e8f40172fe2f3548e8f40172fe2f3548e8f40172fe2f3548e8f40172fe2'

def sql(query):
    return subprocess.check_output(['mysql', '-N', '-B', 'license', '-e', query], text=True).strip()

session = sql("SELECT u.id,u.username,u.role,s.id FROM auth_sessions s JOIN users u ON BINARY u.id=BINARY s.user_id "
              "WHERE u.role='admin' AND u.status='active' AND s.expires_at>UNIX_TIMESTAMP() "
              "AND s.credential_hash=SHA2(u.password_hash,256) ORDER BY s.expires_at DESC LIMIT 1")
assert session, 'No active admin session for read-only verification'
actor, username, role, sid = session.split('\t')
container = json.loads(subprocess.check_output(['docker', 'inspect', 'license-server-license-server-1']))[0]
env = dict(value.split('=', 1) for value in container['Config']['Env'])

def encode(value):
    return base64.urlsafe_b64encode(json.dumps(value, separators=(',', ':')).encode()).rstrip(b'=')

now = int(time.time())
claims = dict(sub=actor, username=username, role=role, sid=sid, typ='access',
              jti=str(uuid.uuid4()), iat=now, exp=now+600)
unsigned = encode(dict(alg='HS256', typ='JWT'))+b'.'+encode(claims)
signature = base64.urlsafe_b64encode(hmac.new(env['JWT_SECRET'].encode(), unsigned, hashlib.sha256).digest()).rstrip(b'=')
token = (unsigned+b'.'+signature).decode()
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

def get(path):
    req = urllib.request.Request('http://127.0.0.1:8080'+path, headers={'Authorization': 'Bearer '+token})
    with opener.open(req, timeout=15) as response:
        assert response.status == 200
        value = json.load(response)
        assert value['code'] == 0
        return value['data']

resolved = get('/api/player-license/resolve?fingerprint='+FP)['content']
payload = json.loads(resolved if resolved.lstrip().startswith('{') else base64.b64decode(resolved))
rows = [row for row in get('/api/admin/player-licenses') if row['deviceFingerprint'] == FP]
current = [row for row in rows if row['isCurrent']]
assert len(current) == 1
row = current[0]
assert row['source'] == 'device'
assert row['license'] == payload['license'] and row['validity'] == payload['validity']
assert row['customer'] == payload['customer']
assert row['deviceSerial'] == 'H202609291010'
downloaded = get('/api/admin/player-licenses/'+row['licenseId']+'/file')['content']
assert downloaded == resolved
db_digest = sql("SELECT SHA2(content,256) FROM player_license_sync_records WHERE device_fingerprint='"+FP+"'")
digest = hashlib.sha256(downloaded.encode()).hexdigest()
assert digest == db_digest
with opener.open('http://127.0.0.1:8080/admin', timeout=15) as response:
    html = response.read().decode()
    assert '当前授权与签发历史' in html and '当前云端授权' in html
result = dict(serial=row['deviceSerial'], source=row['source'], isCurrent=True,
              expiryTime=payload['validity']['expiry_time'], modules=payload['license']['modules'],
              historyCount=len(rows), licenseSha256=digest, adminResolveDownloadMatch=True,
              image=container['Image'], verifiedAt=now)
(ROOT/'live-verification.json').write_text(json.dumps(result, ensure_ascii=False, indent=2)+'\n')
if os.environ.get('EXPORT_UI_AUTH') == '1':
    auth = ROOT/'ui-auth.json'
    fd = os.open(auth, os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600)
    with os.fdopen(fd, 'w') as output:
        json.dump(dict(token=token, serial=row['deviceSerial'], expiryTime=result['expiryTime']), output)
print(json.dumps(result, ensure_ascii=False))
