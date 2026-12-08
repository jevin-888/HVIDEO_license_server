"""Exercise authorized catalog against the isolated regression database/container."""
import importlib.util
import json
from pathlib import Path
import urllib.request

spec = importlib.util.spec_from_file_location('regression', Path(__file__).with_name('regression-test.py'))
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
r.setup()
try:
    r.start()
    token = r.login()['access_token']
    r.call('GET', '/api/vod-updates/catalog', expected=403)
    def catalog():
        request=urllib.request.Request(r.BASE + '/api/vod-updates/catalog', headers={'Authorization':'Bearer '+token})
        with urllib.request.urlopen(request) as response:
            body = json.load(response)
            assert body['code'] == 0
            return body['data']
    assert catalog() == []
    for pid, version, status in [('late', 2, 'published'), ('early', 1, 'published'), ('draft', 3, 'draft')]:
        r.sql(f"INSERT INTO vod_update_packages (id,package_name,package_type,version_code,status,source_file_count,video_file_count,song_count,total_size,created_at,updated_at) VALUES ('{pid}','{pid}','incremental',{version},'{status}',0,0,0,0,1,1)")
    assert [v['package']['id'] for v in catalog()] == ['early', 'late']
    r.sql("INSERT INTO vod_update_files (id,package_id,file_role,file_name,storage_path,download_url,file_size,md5,sha256,import_status,created_at,updated_at) VALUES ('file1','early','video','80000101.mp4','/private/test.mp4','http://127.0.0.1:18080/vod-updates/test.mp4',10,REPEAT('0',32),REPEAT('a',64),'pending',1,1)")
    added = catalog()
    assert added[0]['package']['version_code'] == 1
    assert len(added[0]['files']) == 1
    assert 'storage_path' not in added[0]['files'][0]
    assert 'created_by' not in added[0]['package']
    r.sql("INSERT INTO cloud_vod_songs (id,package_id,source_file_id,song_no,song_name,created_at,updated_at) VALUES ('header','early','file1','song_no','song_name',1,1),('song','early','file1','80000101','Song',1,1)")
    assert catalog()[0]['package']['song_count'] == 1
    r.sql("UPDATE vod_update_packages SET status='archived' WHERE id='early'")
    assert [v['package']['id'] for v in catalog()] == ['late']
    print('PASS authorized catalog: anonymous denied, empty, publication filter, install order, same-version added file, private fields, archived exclusion')
    base='/api/admin/vod-updates'
    agent=r.login('agent-a')['access_token']
    create=dict(package_name='Video only',package_type='video',version_code=100)
    r.call('POST',base,create,agent,403)
    pid=r.call('POST',base,create,token,201)['data']
    r.call('POST',base+'/'+pid+'/publish',{},token,400,raw=True)
    r.call('POST',base+'/'+pid+'/status',{'status':'published'},token,400,raw=True)
    r.call('POST',base+'/'+pid+'/import',{},token,400,raw=True)
    def upload(name, package=pid, expected=200):
        boundary='video-package-isolated-boundary'
        data=(f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="{name}"\r\nContent-Type: application/octet-stream\r\n\r\nvideo-test-data\r\n--{boundary}--\r\n').encode()
        return r.call('POST','/api/admin/vod-update-upload?packageId='+package,data,token,expected,
                      raw=expected!=200,headers={'Content-Type':'multipart/form-data; boundary='+boundary})
    upload('songs.xlsx',expected=400)
    upload('fake.exe',expected=400)
    assert not any((r.ROOT/'vod-updates').rglob('*'))
    uploaded=upload('80000101.HVIDEO')['data']
    metadata={**uploaded,'packageId':pid}
    for name,role in [('songs.xlsx','source'),('songs.xlsx','video'),('fake.exe','video'),('80000101.mp4','source')]:
        r.call('POST',base+'/files',{**metadata,'fileName':name,'fileRole':role},token,400,raw=True)
    file_id=r.call('POST',base+'/files',metadata,token,201)['data']['id']
    p=next(p for p in r.call('GET',base,token=token)['data'] if p['id']==pid)
    assert p['video_file_count']==1 and p['source_file_count']==0 and p['total_size']==uploaded['fileSize']
    r.call('POST',base+'/'+pid+'/publish',{},token)
    video=next(p for p in catalog() if p['package']['id']==pid)
    assert video['package']['package_type']=='video' and len(video['files'])==1
    assert video['files'][0]['file_role']=='video'
    # A repeated upload must never poison the published catalog with two paths
    # that overwrite the same Windows destination. Registration is checked under
    # the package row lock as well, since concurrent uploads can pass preflight.
    before_files = set((r.ROOT/'vod-updates').rglob('*'))
    upload('80000101.hvideo', expected=400)
    assert set((r.ROOT/'vod-updates').rglob('*')) == before_files
    duplicate_error=r.call('POST',base+'/files',{**metadata,'fileName':'80000101.hvideo'},token,400)
    assert duplicate_error['code']==400 and '80000101.hvideo' in duplicate_error['message']
    assert len(next(p for p in catalog() if p['package']['id']==pid)['files'])==1
    detached=r.call('POST',base+'/files',{**metadata,'packageId':None,'fileName':'80000101.hvideo'},token,201)['data']['id']
    r.call('POST',base+'/'+pid+'/files',{'file_ids':[detached]},token,400,raw=True)
    r.call('POST',base+'/'+pid+'/files',{'file_ids':[file_id]},token)
    # Model legacy duplicates to cover both publication routes for every type.
    r.sql(f"UPDATE vod_update_files SET package_id='{pid}' WHERE id='{detached}'")
    r.call('POST',base+'/'+pid+'/publish',{},token,400,raw=True)
    r.call('POST',base+'/'+pid+'/status',{'status':'published'},token,400,raw=True)
    r.sql(f"UPDATE vod_update_files SET package_id=NULL WHERE id='{detached}'")
    import concurrent.futures
    def concurrent_register(_):
        body={**metadata,'fileName':'90000001.hvideo'}
        request=urllib.request.Request(r.BASE+base+'/files', data=json.dumps(body).encode(),
            headers={'Authorization':'Bearer '+token,'Content-Type':'application/json'})
        try:
            with urllib.request.urlopen(request) as response:return response.status
        except urllib.error.HTTPError as error:return error.code
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
        assert sorted(executor.map(concurrent_register,range(2)))==[201,400]
    r.sql(f"DELETE FROM vod_update_files WHERE package_id='{pid}' AND file_name='90000001.hvideo'")
    r.sql(f"UPDATE vod_update_packages SET video_file_count=1,total_size={uploaded['fileSize']} WHERE id='{pid}'")
    print('PASS duplicate upload cleanup, case-insensitive registration, binding, legacy publication and concurrent registration')
    # Editing a package preserves its files, publication state and identity.
    edit_path=base+'/'+pid
    patch=dict(package_name='Renamed',package_type='incremental',version_code=101,description='Notes')
    r.call('PATCH',edit_path,patch,expected=401,raw=True)
    r.call('PATCH',edit_path,patch,agent,403)
    edited=r.call('PATCH',edit_path,patch,token)['data']
    assert edited['id']==pid and edited['status']=='published' and edited['video_file_count']==1
    assert edited['package_name']=='Renamed' and edited['version_code']==101
    assert edited['description']=='Notes'
    edited=r.call('PATCH',edit_path,{'package_type':'video','description':''},token)['data']
    assert edited['package_type']=='video' and edited['description'] is None
    current=next(p for p in catalog() if p['package']['id']==pid)
    assert current['package']['package_type']=='video' and current['files'][0]['id']==file_id
    for bad in [{'package_type':'invalid'}, {'package_name':' '}, {'version_code':0}, {'version_code':-1}, {'status':'draft'}]:
        r.call('PATCH',edit_path,bad,token,400,raw=True)
    r.call('PATCH',base+'/missing',{'package_type':'video'},token,404,raw=True)
    draft=r.call('POST',base,dict(package_name='empty',package_type='incremental',version_code=200),token,201)['data']
    assert r.call('PATCH',base+'/'+draft,{'package_type':'video'},token)['data']['status']=='draft'
    r.call('PATCH',base+'/late',{'package_type':'video'},token,400,raw=True)
    print('PASS package editing authorization, published incremental/video conversion, metadata, unchanged files, invalid values, missing package and empty published package')
    # Binding an existing source or using the alternate publish route cannot bypass the restriction.
    source=r.call('POST',base+'/files',{**metadata,'packageId':'draft','fileName':'songs.xlsx','fileRole':'source'},token,201)['data']['id']
    r.call('PATCH',base+'/draft',{'package_type':'video','package_name':'must rollback'},token,400,raw=True)
    unchanged=next(p for p in r.call('GET',base,token=token)['data'] if p['id']=='draft')
    assert unchanged['package_type']=='incremental' and unchanged['package_name']=='draft'
    assert len(r.call('GET',base+'/draft/files',token=token)['data'])==1
    print('PASS source-containing conversion is rejected atomically without deleting files')
    r.call('POST',base+'/'+pid+'/files',{'file_ids':[source]},token,400,raw=True)
    r.sql(f"UPDATE vod_update_files SET package_id='{pid}' WHERE id='{source}'")
    r.call('POST',base+'/'+pid+'/publish',{},token,400,raw=True)
    r.call('POST',base+'/'+pid+'/status',{'status':'published'},token,400,raw=True)
    print('PASS video-only create, real multipart upload, source rejection/cleanup, forged roles denied, accurate stats, publish/catalog, bind/import/status boundaries')
finally:
    r.clean()
