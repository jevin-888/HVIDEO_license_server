"""Cloud grant HTTP tests in an isolated database and port; no production writes."""
import base64
import importlib.util
import json
import os
from pathlib import Path
spec=importlib.util.spec_from_file_location('regression',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
proof=Path(os.environ['HVIDEO_SMOKE_PROOF_FILE']).read_text().strip()
expired=(Path(__file__).resolve().parents[1]/'tests/fixtures/cloud-update-expired.lic').read_text().strip()
r.setup()
try:
    r.start()
    # Existing non-cloud security, material upload/download, accounting and restore coverage.
    r.tests()
    admin=r.login()['access_token']
    agent=r.login('agent-a')['access_token']
    headers={'X-HVideo-Server-License':proof}
    r.sql("INSERT INTO vod_update_packages (id,package_name,package_type,version_code,status,source_file_count,video_file_count,song_count,total_size,created_at,updated_at) VALUES ('early','云端授权回归','incremental',1,'published',0,1,1,10,1,1)")
    (r.ROOT/'vod-updates/test.mp4').write_bytes(b'test-video')
    r.sql("INSERT INTO vod_update_files (id,package_id,file_role,file_name,storage_path,download_url,file_size,md5,sha256,import_status,created_at,updated_at) VALUES ('file1','early','video','80000101.mp4','/var/www/vod-updates/test.mp4','http://127.0.0.1:18080/vod-updates/test.mp4',10,REPEAT('0',32),REPEAT('a',64),'pending',1,1)")
    paths=['/api/vod-updates/catalog','/api/vod-updates/early/manifest','/api/vod-updates/base','/vod-updates/test.mp4']
    for path in paths:
        r.call('GET',path,expected=403)
        r.call('HEAD',path,expected=403,raw=True)
        r.call('GET',path,token=agent,expected=403)
        r.call('GET',path,headers={'X-HVideo-Server-License':expired},expected=403)
    r.call('POST','/api/vod-updates/check',{'current_version_code':0},expected=403)
    body=r.call('GET','/api/vod-updates/catalog',headers=headers)
    assert body['data'][0]['package']['package_name']=='云端授权回归'
    assert 'storage_path' not in body['data'][0]['files'][0]
    assert r.call('GET','/vod-updates/test.mp4',headers=headers,raw=True)==b'test-video'
    assert r.call('GET','/vod-updates/test.mp4',headers={**headers,'Range':'bytes=0-3'},expected=206,raw=True)==b'test'
    assert r.call('GET','/vod-updates/test.mp4',token=admin,raw=True)==b'test-video'
    value=json.loads(base64.b64decode(proof));value['cloudUpdate']['expiresAt']+=100000
    forged=base64.b64encode(json.dumps(value,separators=(',',':'),ensure_ascii=False).encode()).decode()
    r.call('GET','/api/vod-updates/catalog',headers={'X-HVideo-Server-License':forged},expected=403)
    r.ok('cloud catalog, file and Range enforce signed grant; legacy/expired/tampered/anonymous/agent denied; admin preview preserved')
finally:
    r.clean()
