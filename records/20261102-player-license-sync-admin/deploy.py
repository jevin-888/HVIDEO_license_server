"""Deploy the isolated-tested image; preserve production settings and roll back on failure."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time
import urllib.request

ROOT = Path('/opt/license-server')
BACKUP = ROOT/'backups/player-license-sync-admin-20261102'
TAG = 'license-server:player-license-sync-admin-20261102'
CONTAINER = 'license-server-license-server-1'
OVERRIDE = BACKUP/'temporary-image.yml'
FILES = ['src/player_licenses.rs', 'src/player-license-ui/app.js', 'src/player-license-ui/panel.html', 'src/db.rs', 'src/restore.rs']
BEFORE = ['1865fad222a18c917a1c696f9623d1dc7e56ca9839f0d242e56e0a710849ac7d',
          '551f126aecbc9396b1f29bb514ba78b1661dcde010ab398165e614dcacffd277',
          'b9a07eb706463d005a91da40689c7aa41e58cd3cb7b51373212935b5fb80bfe9',
          'b22cc10d5962f9daf60457a8da8625f659c6c41fd564db4e89399abbe22fb5b2',
          'f0ab3fe47e4ee9deee37660f887b4863251d3c237f3bccfa3a170dd8e2e01a6b']

def out(*args):
    return subprocess.check_output(args, text=True).strip()

def healthy():
    for _ in range(30):
        try:
            with urllib.request.urlopen('http://127.0.0.1:8080/health', timeout=2) as response:
                if response.status == 200:
                    return
        except OSError:
            pass
        time.sleep(1)
    raise RuntimeError('Health check failed')

def idle():
    assert out('mysql', '-N', '-B', 'license', '-e', 'SELECT COUNT(*) FROM server_update_records WHERE status<>2') == '0', 'Unfinished updates'
    assert out('mysql', '-N', '-B', 'license', '-e', 'SELECT COUNT(*) FROM vod_upload_sessions WHERE received<file_size') == '0', 'Unfinished uploads'
    assert not out('ss', '-Htan', 'state', 'established', '( sport = :8080 )'), 'Active HTTP connections'
    pid = out('docker', 'inspect', CONTAINER, '--format', '{{.State.Pid}}')
    for fd in Path('/proc/'+pid+'/fd').iterdir():
        try:
            target = os.readlink(fd)
        except FileNotFoundError:
            continue
        assert not target.startswith(('/var/www/materials/', '/var/www/vod-updates/', '/var/www/downloads/')), 'Open media file'

def switch(image):
    OVERRIDE.write_text('services:\n  license-server:\n    image: '+image+'\n')
    subprocess.run(['docker', 'compose', '-f', str(ROOT/'docker-compose.host-mysql.yml'), '-f', str(OVERRIDE),
                    '--env-file', str(ROOT/'.env.host-mysql'), 'up', '-d', '--no-build', '--pull', 'never'], cwd=ROOT, check=True)

with (BACKUP/'deployment.lock').open('w') as lock:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    old = (BACKUP/'image-before.txt').read_text().strip()
    assert out('docker', 'inspect', CONTAINER, '--format', '{{.Image}}') == old, 'Production image changed'
    candidate = out('docker', 'image', 'inspect', TAG, '--format', '{{.Id}}')
    default_before = out('docker', 'image', 'inspect', 'license-server-license-server:latest', '--format', '{{.Id}}')
    assert (BACKUP/'tested-image.txt').read_text().strip() == candidate, 'Candidate differs from tested image'
    for name, digest in zip(FILES, BEFORE):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == digest, 'Production source changed: '+name
    subprocess.run(['docker', 'tag', old, 'license-server:before-player-license-sync-admin-20261102'], check=True)
    with (BACKUP/'database-before.sql').open('wb') as dump:
        os.chmod(dump.name, 0o600)
        subprocess.run(['mysqldump', '--single-transaction', '--set-gtid-purged=OFF', 'license'], stdout=dump, check=True)
    idle()
    try:
        switch(TAG)
        healthy()
        assert out('docker', 'inspect', CONTAINER, '--format', '{{.Image}}') == candidate
        result = json.loads(out('python3', str(BACKUP/'verify-live.py')))
        for name in FILES:
            shutil.copy2(BACKUP/'build'/name, ROOT/name)
        subprocess.run(['docker', 'tag', candidate, 'license-server-license-server:latest'], check=True)
        (BACKUP/'deployment.json').write_text(json.dumps(dict(image=candidate, previousImage=old, healthHttp=200,
            serial=result['serial'], adminResolveDownloadMatch=True), indent=2)+'\n')
        print(json.dumps(result))
    except Exception:
        switch('license-server:before-player-license-sync-admin-20261102')
        subprocess.run(['docker', 'tag', default_before, 'license-server-license-server:latest'], check=True)
        healthy()
        subprocess.run(['tar', '-xzf', str(BACKUP/'source-before.tgz'), '-C', str(ROOT), *FILES], check=True)
        print('Restored previous production image and source')
        raise
    finally:
        OVERRIDE.unlink(missing_ok=True)
