"""Deploy the verified fixed image only, while idle; automatically roll back on failure."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
import urllib.error
import urllib.request

ROOT = Path('/opt/license-server')
BACKUP = ROOT / 'backups/admin-browser-dependencies-20261029'
OLD = 'sha256:d493bfcbf9fd41858f44179d808b4d8bfe25f887365eed6d4bb7609a516f1a20'
NEW = 'sha256:9b25b4206fd795999911e44db270c57519a57f5846c0275d0db789263de0f101'
TAG = 'license-server:admin-browser-dependencies-20261029'
CONTAINER = 'license-server-license-server-1'
OVERRIDE = BACKUP / 'temporary-image-override.yml'

def output(*args):
    return subprocess.check_output(args, text=True).strip()

def sql(query):
    return output('mysql', '-N', '-B', 'license', '-e', query)

def idle():
    assert sql('SELECT COUNT(*) FROM server_update_records WHERE status <> 2') == '0', 'Unfinished song updates'
    assert sql('SELECT COUNT(*) FROM vod_upload_sessions WHERE received < file_size') == '0', 'Unfinished VOD uploads'
    assert not output('ss', '-Htan', 'state', 'established', '( sport = :8080 )'), 'Active HTTP connections'
    pid = output('docker', 'inspect', CONTAINER, '--format', '{{.State.Pid}}')
    for fd in Path('/proc/' + pid + '/fd').iterdir():
        try:
            target = os.readlink(fd)
        except FileNotFoundError:
            continue
        assert not target.startswith(('/var/www/materials/', '/var/www/vod-updates/', '/var/www/downloads/')), 'Open media file'
    for directory in ['materials', 'vod-updates', 'downloads']:
        path = Path('/var/www') / directory
        assert not any(p.is_file() and time.time() - p.stat().st_mtime < 300 for p in path.glob('.tmp*')), 'Recent multipart file'
    path = Path('/var/www/vod-updates/.incomplete')
    assert not path.exists() or not any(p.is_file() for p in path.iterdir()), 'Incomplete VOD files'

def source_check():
    manifest = json.loads((BACKUP / 'verified-source.json').read_text())
    for name, expected in manifest.items():
        assert hashlib.sha256((ROOT / name).read_bytes()).hexdigest() == expected, 'Source changed: ' + name

def switch(image):
    OVERRIDE.write_text('services:\n  license-server:\n    image: ' + image + '\n')
    subprocess.run(['docker', 'compose', '-f', str(ROOT / 'docker-compose.host-mysql.yml'), '-f', str(OVERRIDE), '--env-file', str(ROOT / '.env.host-mysql'), 'up', '-d', '--no-build'], cwd=ROOT, check=True)

def healthy():
    for _ in range(30):
        try:
            with urllib.request.urlopen('http://127.0.0.1:8080/health', timeout=2) as response:
                if response.status == 200:
                    return
        except OSError:
            time.sleep(1)
    raise RuntimeError('Health check failed')

with (BACKUP / 'deployment.lock').open('w') as lock:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    assert output('docker', 'inspect', CONTAINER, '--format', '{{.Image}}') == OLD, 'Production image changed'
    assert output('docker', 'image', 'inspect', TAG, '--format', '{{.Id}}') == NEW, 'Candidate tag changed'
    assert json.loads((BACKUP / 'isolated-regression.json').read_text())['total'] == 10
    source_check()
    idle()
    before = sql('SELECT COUNT(*),COALESCE(SUM(file_size),0) FROM materials')
    database = BACKUP / ('database-before-' + str(time.time_ns()) + '.sql')
    with database.open('xb') as destination:
        os.chmod(database, 0o600)
        subprocess.run(['mysqldump', '--single-transaction', '--set-gtid-purged=OFF', 'license'], stdout=destination, check=True)
    source_check()
    idle()
    switched = False
    try:
        switched = True
        switch(TAG)
        healthy()
        assert output('docker', 'inspect', CONTAINER, '--format', '{{.Image}}') == NEW
        with urllib.request.urlopen('http://127.0.0.1:8080/admin') as response:
            assert response.status == 200
            assert response.headers.get('Cross-Origin-Opener-Policy') is None
            assert response.headers.get('Cross-Origin-Embedder-Policy') is None
            html = response.read().decode()
            assert 'src="https://unpkg.com' not in html and 'src="https://cdnjs.cloudflare.com' not in html
            assert 'src="/admin-assets/crypto-js-4.1.1/crypto-js.js"' in html
        for asset in ['crypto-js-4.1.1/crypto-js.js', 'ffmpeg-0.12.10/ffmpeg.js', 'ffmpeg-0.12.10/814.ffmpeg.js', 'ffmpeg-util-0.12.1/index.js', 'ffmpeg-core-0.12.6/ffmpeg-core.js', 'ffmpeg-core-0.12.6/ffmpeg-core.wasm']:
            request = urllib.request.Request('http://127.0.0.1:8080/admin-assets/' + asset, method='HEAD')
            with urllib.request.urlopen(request) as response:
                assert response.status == 200
        assert sql('SELECT COUNT(*),COALESCE(SUM(file_size),0) FROM materials') == before, 'Materials changed during rollout'
        source_check()
        result = {'image': NEW, 'previousImage': OLD, 'startedAt': output('docker', 'inspect', CONTAINER, '--format', '{{.State.StartedAt}}'), 'healthHttp': 200, 'adminHttp': 200, 'httpIsolationHeadersAbsent': True, 'assetsAvailable': 6, 'materialStatisticsUnchanged': True}
        (BACKUP / 'deployment.json').write_text(json.dumps(result, indent=2) + '\n')
        print(json.dumps(result))
    except Exception:
        if switched:
            switch(OLD)
            healthy()
            print('Restored previous production image after failed validation')
        raise
    finally:
        OVERRIDE.unlink(missing_ok=True)
