#!/usr/bin/env python3
"""Disposable HTTP regression of a fixed candidate image; never restores production."""
import concurrent.futures
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import time
import urllib.request

spec=importlib.util.spec_from_file_location('regression',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
IMAGE='license-server:vod-resume-20261012'

def main():
    r.setup()
    try:
        cmd=['docker','run','-d','--name',r.CONTAINER,'--add-host','host.docker.internal:host-gateway',
             '-p','127.0.0.1:18080:8080','--env-file',str(r.ROOT/'server.env')]
        for folder in ['materials','downloads','vod-updates']:
            cmd+=['-v',str(r.ROOT/folder)+':/var/www/'+folder]
        subprocess.run(cmd+[IMAGE],check=True,stdout=subprocess.DEVNULL)
        for _ in range(45):
            try:
                with urllib.request.urlopen(r.BASE+'/health',timeout=2) as response:
                    if response.status==200:break
            except OSError:time.sleep(1)
        else:raise RuntimeError('Isolated health failed')
        token=r.login()['access_token']; agent=r.login('agent-a')['access_token']
        start='/api/admin/vod-upload-sessions'
        r.call('POST',start,{},expected=401,raw=True)
        r.call('POST',start,{},agent,403,raw=True)
        package=r.call('POST','/api/admin/vod-updates',{'package_name':'resume-test','version_code':20261012,'package_type':'video'},token,201)['data']
        content=b'abcdefghij'*500000
        body={'packageId':package,'fileName':'60000321.hvideo','fileSize':len(content),'sha256':hashlib.sha256(content).hexdigest()}
        state=r.call('POST',start,body,token)['data'];uid=state['uploadId'];chunk=f'{start}/{uid}/chunk'
        cut=state['chunkSize'];first=content[:cut]
        r.call('PUT',chunk+'?offset=0',first,token)
        r.call('PUT',chunk+'?offset=0',first,token)
        r.call('PUT',chunk+'?offset=0',b'bad',token,409)
        r.call('PUT',chunk+'?offset='+str(cut+1),b'a',token,409)
        r.call('POST',f'{start}/{uid}/complete',{},token,409)
        # A container restart preserves files and the last committed database offset.
        subprocess.run(['docker','restart',r.CONTAINER],check=True,stdout=subprocess.DEVNULL)
        for _ in range(30):
            try:
                resumed=r.call('POST',start,body,token)['data'];break
            except OSError:time.sleep(1)
        else:raise RuntimeError('Restart failed')
        assert resumed['uploadId']==uid and resumed['offset']==cut
        partial=r.ROOT/'vod-updates'/'.incomplete'/f'{uid}.part'
        with partial.open('ab') as f:f.write(b'unacknowledged')
        r.call('PUT',chunk+'?offset='+str(cut),content[cut:],token)
        # Concurrent completion must produce one registered record.
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
            results=list(executor.map(lambda _:r.call('POST',f'{start}/{uid}/complete',{},token),range(2)))
        print('CONCURRENT_COMPLETE',results,flush=True)
        assert results[0]['data']['fileId']==results[1]['data']['fileId']
        assert r.call('POST',start,body,token)['data']['skipped']
        record=r.sql('SELECT file_size,md5,sha256,storage_path FROM vod_update_files').strip().split('\t')
        assert int(record[0])==len(content) and record[1]==hashlib.md5(content).hexdigest() and record[2]==body['sha256']
        path=r.ROOT/'vod-updates'/uid/body['fileName'];assert path.read_bytes()==content
        assert r.sql('SELECT video_file_count,total_size FROM vod_update_packages').strip()==f'1\t{len(content)}'
        r.call('POST',start,{**body,'sha256':'f'*64},token,409)
        assert r.call('POST',start,{**body,'fileName':'60000321.HVIDEO'},token)['data']['skipped']
        r.sql('UPDATE vod_update_files SET sha256=NULL')
        assert r.call('POST',start,body,token)['data']['skipped']
        broken={**body,'fileName':'broken.mp4','fileSize':3,'sha256':'0'*64}
        bid=r.call('POST',start,broken,token)['data']['uploadId']
        r.call('PUT',f'{start}/{bid}/chunk?offset=0',b'abc',token)
        r.call('POST',f'{start}/{bid}/complete',{},token,409)
        assert r.call('POST',start,broken,token)['data']['offset']==0
        assert r.sql('SELECT COUNT(*) FROM vod_update_files').strip()=='1'
        # Lock waits must not freeze an old snapshot and undercount two files.
        pending=[]
        for name in ['parallel-a.mp4','parallel-b.mp4']:
            sid=r.call('POST',start,{**body,'fileName':name},token)['data']['uploadId']
            r.call('PUT',f'{start}/{sid}/chunk?offset=0',first,token)
            r.call('PUT',f'{start}/{sid}/chunk?offset={cut}',content[cut:],token)
            pending.append(sid)
        lock=subprocess.Popen(['mysql','--batch','--raw','--skip-column-names','--unbuffered',r.DB,'-e',
            f"START TRANSACTION; SELECT id FROM vod_update_packages WHERE id='{package}' FOR UPDATE; DO SLEEP(2); COMMIT;"],stdout=subprocess.PIPE,text=True)
        try:
            assert lock.stdout.readline().strip()==package
            with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
                list(executor.map(lambda sid:r.call('POST',f'{start}/{sid}/complete',{},token),pending))
        finally:
            lock.wait(timeout=10)
            lock.stdout.close()
        assert r.sql('SELECT video_file_count,total_size FROM vod_update_packages').strip()==f'3\t{3*len(content)}'
        page=r.call('GET','/admin',raw=True).decode()
        assert 'vod-upload-sessions' in page and '/* VOD_SHA256 */' not in page
        print('PASS candidate HTTP: auth, >4MiB upload, restart resume, lost acknowledgements, stale tail, concurrent completion and counts, skip/conflict, hashes and corrupt-file reset',flush=True)
        r.tests()
    finally:
        r.clean()

if __name__=='__main__':main()
