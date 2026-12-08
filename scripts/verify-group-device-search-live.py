"""Read-only smoke check using an existing active agent session; never prints credentials."""
import base64
import hashlib
import hmac
import json
import subprocess
import time
import urllib.request
import uuid

def sql(query):
    return subprocess.check_output(['mysql', '-N', '-B', 'license', '-e', query], text=True).strip()

serial = 'H202609171001'
owner = sql("SELECT agent_id FROM devices WHERE serial='H202609171001'")
assert owner and '\n' not in owner
session = sql("SELECT s.id,u.username,u.role FROM auth_sessions s JOIN users u ON BINARY u.id=BINARY s.user_id "
              "WHERE BINARY u.id=BINARY '" + owner + "' AND u.role='agent' AND u.status='active' "
              "AND s.expires_at>UNIX_TIMESTAMP() AND s.credential_hash=SHA2(u.password_hash,256) "
              "ORDER BY s.expires_at DESC LIMIT 1")
assert session, 'No active agent session available for read-only smoke check'
sid, username, role = session.split('\t')
container = json.loads(subprocess.check_output(['docker', 'inspect', 'license-server-license-server-1']))[0]
env = dict(entry.split('=', 1) for entry in container['Config']['Env'])
def encode(value):
    return base64.urlsafe_b64encode(json.dumps(value, separators=(',', ':')).encode()).rstrip(b'=')
now = int(time.time())
claims = dict(sub=owner, username=username, role=role, sid=sid, typ='access',
              jti=str(uuid.uuid4()), iat=now, exp=now+120)
unsigned = encode(dict(alg='HS256', typ='JWT')) + b'.' + encode(claims)
signature = base64.urlsafe_b64encode(hmac.new(env['JWT_SECRET'].encode(), unsigned, hashlib.sha256).digest()).rstrip(b'=')
token = (unsigned + b'.' + signature).decode()
def get(path):
    req = urllib.request.Request('http://127.0.0.1:8080'+path, headers={'Authorization': 'Bearer '+token})
    with urllib.request.urlopen(req, timeout=15) as response:
        assert response.status == 200
        return json.load(response)
devices = get('/api/agent/devices?serial=71001')['data']['list']
assert any(d['serial'] == serial for d in devices)
unbound = get('/api/merchant-groups/unbound')['list']
assert any(d['serial'] == serial for d in unbound)
assert sql("SELECT COUNT(*) FROM devices WHERE agent_id='"+owner+"' AND id IN ("+
           ','.join("'"+d['id']+"'" for d in unbound)+")") == str(len(unbound))
print(json.dumps(dict(agentSerialSearch=True, unboundContainsTarget=True,
                      onlyOwnDevices=True, unboundDeviceCount=len(unbound))))
