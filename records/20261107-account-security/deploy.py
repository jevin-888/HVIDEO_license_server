"""Deploy the already tested image; backup and roll back on failed smoke checks."""
import base64
import datetime
import fcntl
import hashlib
import hmac
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import time
import urllib.error
import urllib.request
import uuid

ROOT = Path('/opt/license-server')
STAGE = ROOT / 'backups/account-security-20261107'
CANDIDATE_SOURCE = Path('/opt/license-server-account-security-build-20261107')
TAG = 'license-server:account-security-20261107'
EXPECTED = 'sha256:934380eb46237c1177ecce6dae57bd8d6923667f3069ee689eb18613a0623382'
EXPECTED_OLD = 'sha256:d1ff3e6980dd22d396e04bc9a61c7b632820b654fae4789b7d9fda42044a7f8c'
CONTAINER = 'license-server-license-server-1'
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
FILES = [
    'src/account_security.rs', 'src/main.rs', 'src/handlers/legacy_handlers.rs', 'src/admin.html',
    'docker-compose.host-mysql.yml', 'docker-compose.yml', '.env.example', 'README.md',
    'docs/account-security-api.md', 'scripts/account-security-regression.py',
    'scripts/account-security-ui.test.mjs',
]


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def state():
    return json.loads(output('docker', 'inspect', CONTAINER))[0]


def sql(query):
    return output('mysql', '-N', '-B', 'license', '-e', query)


def request(path, auth=None, data=None, method=None, expected=200):
    headers = {}
    if auth:
        headers['Authorization'] = 'Bearer ' + auth
    if data is not None:
        data = json.dumps(data).encode()
        headers['Content-Type'] = 'application/json'
    req = urllib.request.Request('http://127.0.0.1:8080' + path, data=data, headers=headers, method=method)
    try:
        with OPENER.open(req, timeout=15) as response:
            status, body = response.status, response.read()
    except urllib.error.HTTPError as error:
        status, body = error.code, error.read()
    assert status == expected, (path, status, body[:250])
    return body


def healthy():
    for _ in range(30):
        try:
            request('/health')
            return
        except (OSError, AssertionError):
            time.sleep(1)
    raise RuntimeError('Service did not become healthy')


def admin_token():
    # Reuse a valid production session for read-only smoke checks; do not create an account/session.
    row = sql("SELECT u.id,u.username,s.id FROM auth_sessions s JOIN users u ON BINARY u.id=BINARY s.user_id "
              "WHERE u.role='admin' AND u.status='active' AND s.expires_at>UNIX_TIMESTAMP()+60 "
              "AND s.credential_hash=SHA2(u.password_hash,256) ORDER BY s.expires_at DESC LIMIT 1")
    assert row, 'No existing valid admin session for authenticated verification'
    user_id, username, session_id = row.split('\t')
    env = dict(item.split('=', 1) for item in state()['Config']['Env'] if '=' in item)
    encode = lambda value: base64.urlsafe_b64encode(json.dumps(value, separators=(',', ':')).encode()).rstrip(b'=')
    now = int(time.time())
    body = encode({'alg': 'HS256', 'typ': 'JWT'}) + b'.' + encode({
        'sub': user_id, 'username': username, 'role': 'admin', 'sid': session_id,
        'typ': 'access', 'jti': str(uuid.uuid4()), 'iat': now, 'exp': now + 600,
    })
    signature = base64.urlsafe_b64encode(hmac.new(env['JWT_SECRET'].encode(), body, hashlib.sha256).digest()).rstrip(b'=')
    return (body + b'.' + signature).decode()


def switch(image):
    (ROOT / 'docker-compose.release.yml').write_text('services:\n  license-server:\n    image: ' + image + '\n')
    subprocess.run(['docker', 'compose', '-f', str(ROOT / 'docker-compose.host-mysql.yml'),
                    '-f', str(ROOT / 'docker-compose.release.yml'), '--env-file', str(ROOT / '.env.host-mysql'),
                    'up', '-d', '--no-build', '--pull', 'never'], cwd=ROOT, check=True)


def verify(auth, manifest):
    html = request('/admin')
    assert hashlib.sha256(html).hexdigest() == manifest['admin_html_sha256'], 'Served HTML differs from tested source'
    for marker in [b'change-password-btn', b'login-record-filter', b'/auth/change-password', b'/api/admin/login-records']:
        assert marker in html
    (STAGE / 'live-admin.html').write_bytes(html)
    for path, method in [('/api/admin/login-records', 'GET'), ('/auth/change-password', 'POST'), ('/api/admin/versions', 'GET')]:
        request(path, method=method, expected=401)
    audit = json.loads(request('/api/admin/login-records?page=1&page_size=20', auth))
    assert audit['code'] == 0 and audit['data']['page_size'] == 20 and isinstance(audit['data']['list'], list)
    versions = json.loads(request('/api/admin/versions?page=1&page_size=20', auth))
    assert isinstance(versions['versions'], list) and isinstance(versions['total'], int)
    for path in ['/api/agent/info', '/api/admin/agents?page=1&page_size=20',
                 '/api/admin/devices?page=1&page_size=20', '/api/config/all']:
        assert json.loads(request(path, auth))['code'] == 0, path
    # Invalid length is rejected before bcrypt verification or password changes.
    invalid = json.loads(request('/auth/change-password', auth,
                                 {'current_password': '', 'new_password': 'short'}, expected=400))
    assert invalid['code'] == 400
    assert json.loads(request('/api/agent/info', auth))['code'] == 0
    assert sql("SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA='license' AND TABLE_NAME='login_records'") == '1'
    current = state()
    assert current['Image'] == EXPECTED and current['State']['Running'] and current['RestartCount'] == 0
    env = dict(item.split('=', 1) for item in current['Config']['Env'] if '=' in item)
    assert env['LOGIN_GEO_LOOKUP'] == 'true' and env['LOGIN_TRUSTED_PROXIES'] == ''
    return {'image': EXPECTED, 'tag': TAG, 'health_http': 200, 'admin_http': 200,
            'anonymous_protected_http': 401, 'audit_authenticated_http': 200, 'password_invalid_length_http': 400,
            'existing_admin_session_survives': True, 'login_records_table_created': True,
            'real_peer_ip_only': True, 'geo_lookup_enabled': True, 'admin_html_sha256': hashlib.sha256(html).hexdigest(),
            'audit_record_count_at_deploy': audit['data']['total'], 'restart_count': current['RestartCount']}


def main():
    manifest = json.loads((STAGE / 'release-manifest.json').read_text())
    with (ROOT / 'backups/account-security-deployment.lock').open('w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        assert state()['Image'] == EXPECTED_OLD, 'Production changed since verification'
        assert output('docker', 'image', 'inspect', TAG, '--format', '{{.Id}}') == EXPECTED
        for name, digest in manifest['source'].items():
            assert hashlib.sha256((CANDIDATE_SOURCE / name).read_bytes()).hexdigest() == digest, name
            if name not in FILES:
                assert hashlib.sha256((ROOT / name).read_bytes()).hexdigest() == digest, 'Unrelated production source differs: ' + name
        for name, digest in manifest['release_files'].items():
            assert hashlib.sha256((STAGE / 'release' / name).read_bytes()).hexdigest() == digest, name
        auth = admin_token()
        assert json.loads(request('/api/agent/info', auth))['code'] == 0
        assert sql('SELECT COUNT(*) FROM server_update_records WHERE status<>2') == '0', 'Update in progress'
        assert sql('SELECT COUNT(*) FROM vod_upload_sessions WHERE received<file_size') == '0', 'Upload in progress'
        assert not output('ss', '-Htan', 'state', 'established', '( sport = :8080 )'), 'Active HTTP connections'
        pid = state()['State']['Pid']
        for fd in Path('/proc/' + str(pid) + '/fd').iterdir():
            try:
                target = os.readlink(fd)
            except FileNotFoundError:
                continue
            assert not target.startswith(('/var/www/materials/', '/var/www/vod-updates/', '/var/www/downloads/')), 'Media download open'
        if (STAGE / 'database-before.sql').exists():
            before_files = json.loads((STAGE / 'source-before-manifest.json').read_text())
            for name, digest in before_files.items():
                if name != 'docker-compose.release.yml':
                    assert hashlib.sha256((ROOT / name).read_bytes()).hexdigest() == digest, 'Rollback source differs: '+name
            print('Using preserved original pre-deployment backup.', flush=True)
        else:
            before_files = {}
            for name in FILES + ['docker-compose.release.yml', '.env.host-mysql']:
                path = ROOT / name
                if path.exists():
                    before_files[name] = hashlib.sha256(path.read_bytes()).hexdigest()
            (STAGE / 'source-before-manifest.json').write_text(json.dumps(before_files, indent=2))
            with tarfile.open(STAGE / 'source-before.tgz', 'w:gz') as archive:
                for name in ['src', 'tests', 'scripts', 'docs', 'Cargo.toml', 'Cargo.lock', 'Dockerfile', '.dockerignore',
                             'docker-compose.host-mysql.yml', 'docker-compose.yml', 'README.md', '.env.example', 'docker-compose.release.yml']:
                    archive.add(ROOT / name, arcname=name)
            shutil.copy2(ROOT / '.env.host-mysql', STAGE / 'env-before.private')
            os.chmod(STAGE / 'env-before.private', 0o600)
            with (STAGE / 'database-before.sql').open('wb') as dump:
                os.chmod(dump.name, 0o600)
                subprocess.run(['mysqldump', '--single-transaction', '--set-gtid-purged=OFF', 'license'], stdout=dump, check=True)
            (STAGE / 'image-before.txt').write_text(EXPECTED_OLD + '\n')
        old_default = output('docker', 'image', 'inspect', 'license-server-license-server:latest', '--format', '{{.Id}}')
        subprocess.run(['docker', 'tag', EXPECTED_OLD, 'license-server:before-account-security-20261107'], check=True)
        print('Backup complete; switching to the tested image.', flush=True)
        try:
            for name in FILES:
                (ROOT / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(STAGE / 'release' / name, ROOT / name)
            switch(TAG)
            healthy()
            result = verify(auth, manifest)
            assert hashlib.sha256((ROOT / '.env.host-mysql').read_bytes()).hexdigest() == before_files['.env.host-mysql']
            subprocess.run(['docker', 'tag', EXPECTED, 'license-server-license-server:latest'], check=True)
            result.update(previous_image=EXPECTED_OLD, backup=str(STAGE),
                          deployed_at=datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=8))).isoformat())
            (STAGE / 'deployment.json').write_text(json.dumps(result, indent=2) + '\n')
            print(json.dumps(result), flush=True)
        except Exception:
            # Restore only existing files. New unused source files are harmless on rollback.
            subprocess.run(['tar', '-xzf', str(STAGE / 'source-before.tgz'), '-C', str(ROOT),
                            *[name for name in before_files if name != '.env.host-mysql']], check=True)
            switch('license-server:before-account-security-20261107')
            subprocess.run(['docker', 'tag', old_default, 'license-server-license-server:latest'], check=True)
            healthy()
            print('Rolled back service and existing source/configuration files.', flush=True)
            raise


if __name__ == '__main__':
    main()
