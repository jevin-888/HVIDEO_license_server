"""Deploy the fixed, tested group-search image with rollback and read-only verification."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
import urllib.request

ROOT=Path('/opt/license-server')
BACKUP=ROOT/'backups/merchant-group-device-search-20261101'
CONTAINER='license-server-license-server-1'
NEW='sha256:99643f3d995a953b73e115054673b96a5a16778303d5c0b49ff8d2339d164240'
OLD='sha256:2cfeab48bdd041eb46a9d8fafea6d2b8cd345c82c32dcd18bff152b333deb5da'
TAG='license-server:merchant-group-device-search-20261101'
OVERRIDE=BACKUP/'temporary-image.yml'
def out(*args):
    return subprocess.check_output(args,text=True).strip()
def idle():
    assert out('mysql','-N','-B','license','-e','SELECT COUNT(*) FROM server_update_records WHERE status<>2')=='0','Unfinished updates'
    assert out('mysql','-N','-B','license','-e','SELECT COUNT(*) FROM vod_upload_sessions WHERE received<file_size')=='0','Unfinished uploads'
    assert not out('ss','-Htan','state','established','( sport = :8080 )'),'Active HTTP connections'
    pid=out('docker','inspect',CONTAINER,'--format','{{.State.Pid}}')
    for fd in Path('/proc/'+pid+'/fd').iterdir():
        try: target=os.readlink(fd)
        except FileNotFoundError: continue
        assert not target.startswith(('/var/www/materials/','/var/www/vod-updates/','/var/www/downloads/')),'Open media file'
    for directory in ['materials','vod-updates','downloads']:
        assert not any(p.is_file() and time.time()-p.stat().st_mtime<180 for p in (Path('/var/www')/directory).rglob('.tmp*')),'Recent temporary media'
    incomplete=Path('/var/www/vod-updates/.incomplete')
    assert not incomplete.exists() or not any(p.is_file() for p in incomplete.iterdir()),'Incomplete media'
def switch(image):
    OVERRIDE.write_text('services:\n  license-server:\n    image: '+image+'\n')
    subprocess.run(['docker','compose','-f',str(ROOT/'docker-compose.host-mysql.yml'),'-f',str(OVERRIDE),'--env-file',str(ROOT/'.env.host-mysql'),'up','-d','--no-build','--pull','never'],cwd=ROOT,check=True)
def healthy():
    for _ in range(30):
        try:
            with urllib.request.urlopen('http://127.0.0.1:8080/health',timeout=2) as response:
                if response.status==200:return
        except OSError:pass
        time.sleep(1)
    raise RuntimeError('Health check failed')
with (BACKUP/'deployment.lock').open('w') as lock:
    fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
    assert out('docker','inspect',CONTAINER,'--format','{{.Image}}')==OLD,'Production changed'
    assert (BACKUP/'image-before.txt').read_text().strip()==OLD
    assert out('docker','image','inspect','license-server-license-server:latest','--format','{{.Id}}')==NEW,'Candidate changed'
    assert hashlib.sha256((ROOT/'src/admin.html').read_bytes()).hexdigest()=='e83402dd84e7524ab491becd76cc1f26b6e1f75fb949f4283731bb0843206090','Source changed'
    subprocess.run(['docker','tag',NEW,TAG],check=True)
    idle()
    try:
        switch(TAG)
        healthy()
        assert out('docker','inspect',CONTAINER,'--format','{{.Image}}')==NEW
        with urllib.request.urlopen('http://127.0.0.1:8080/admin',timeout=10) as response:
            html=response.read().decode()
            assert 'id="unbound-device-search"' in html and 'function filterUnboundDevices()' in html
        result=json.loads(out('python3',str(BACKUP/'verify-live.py')))
        result.update(image=NEW,healthHttp=200,searchInputPresent=True)
        (BACKUP/'deployment.json').write_text(json.dumps(result,indent=2)+'\n')
        print(json.dumps(result))
    except Exception:
        switch('license-server:before-merchant-group-device-search-20261101')
        healthy()
        print('Restored previous production image')
        raise
    finally:
        OVERRIDE.unlink(missing_ok=True)
