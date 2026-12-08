"""Isolated update-report identity, retry ordering, filtering and package-independent retention."""
import importlib.util,json,uuid,concurrent.futures
from pathlib import Path
spec=importlib.util.spec_from_file_location('r',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
r.setup()
try:
 r.start();r.tests()
 admin=r.login()['access_token'];agent=r.login('agent-a')['access_token']
 base='/api/admin/server-update-records';report='/api/server-update-records/report'
 r.call('GET',base,expected=401,raw=True);r.call('GET',base,token=agent,expected=403)
 proof=(Path(__file__).resolve().parents[1]/'tests/fixtures/cloud-update-expired.lic').read_text().strip()
 import base64
 machine=json.loads(base64.b64decode(proof))['machineCode']
 headers={'X-HVideo-Server-License':proof}
 entry=dict(id=str(uuid.uuid4()),taskId=str(uuid.uuid4()),packageId=str(uuid.uuid4()),packageName='记录 <script> 测试',packageType='video',versionCode=1,packageRevision='abc',videoCount=2,importedCount=None,fileSize=100,downloadedSize=20,status=1,localPath='D:/视频',message='下载中',startedAt='2026-09-25T00:00:00Z',updatedAt='2026-09-25T00:00:01Z',finishedAt=None,sequence=1)
 r.call('POST',report,entry,expected=403)
 r.call('POST',report,entry,headers={'X-HVideo-Server-License':proof[:-4]+'AAAA'},expected=403)
 r.call('POST',report,{**entry,'machineCode':'forged'},headers=headers,expected=400)
 r.call('POST',report,{**entry,'sequence':0},headers=headers,expected=400)
 r.call('POST',report,{**entry,'status':2},headers=headers,expected=400)
 r.call('POST',report,entry,headers=headers)
 r.call('GET','/api/vod-updates/catalog',headers=headers,expected=403)
 rows=r.call('GET',base,token=admin)['data'];assert rows['total']==1 and rows['items'][0]['machineCode']==machine
 r.ok('signed identity derived by server, tampering/spoofing rejected, expired proof can report but cannot download')
 done={**entry,'status':2,'sequence':3,'downloadedSize':100,'importedCount':2,'finishedAt':'2026-09-25T00:01:00Z','message':'更新完成'}
 r.call('POST',report,done,headers=headers)
 with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
  list(executor.map(lambda v:r.call('POST',report,v,headers=headers),[entry,done,{**entry,'sequence':2},done]))
 rows=r.call('GET',base,token=admin)['data'];assert rows['total']==1 and rows['items'][0]['sequence']==3 and rows['items'][0]['status']==2
 retry={**entry,'id':str(uuid.uuid4()),'status':3,'finishedAt':'2026-09-25T00:02:00Z','message':'磁盘空间不足'}
 r.call('POST',report,retry,headers=headers)
 assert r.call('GET',base+'?status=3',token=admin)['data']['total']==1
 assert r.call('GET',base+'?machineCode=unknown',token=admin)['data']['total']==0
 from urllib.parse import urlencode
 assert r.call('GET',base+'?'+urlencode({'package':'记录'}),token=admin)['data']['total']==2
 for i in range(21):r.call('POST',report,{**done,'id':str(uuid.uuid4())},headers=headers)
 assert len(r.call('GET',base+'?page=1',token=admin)['data']['items'])==20
 assert len(r.call('GET',base+'?page=2',token=admin)['data']['items'])==3
 r.sql('DELETE FROM vod_update_packages')
 assert r.call('GET',base,token=admin)['data']['total']==23
 r.ok('concurrent duplicate/out-of-order reports, separate attempts, pagination/filters and package-independent retention')
 sync='/api/server-update-records/sync-deletions'
 empty={'deleteIds':[],'ackIds':[]}
 target=base+'/'+machine+'/'+done['id']
 r.call('DELETE',target,expected=401,raw=True)
 r.call('DELETE',target,token=agent,expected=403)
 active={**entry,'id':str(uuid.uuid4())}
 r.call('POST',report,active,headers=headers)
 r.call('DELETE',base+'/'+machine+'/'+active['id'],token=admin,expected=409)
 r.call('POST',sync,empty,expected=403)
 r.call('POST',sync,{**empty,'machineCode':machine},headers=headers,expected=400)
 r.call('POST',sync,{'deleteIds':['bad'],'ackIds':[]},headers=headers,expected=400)
 r.call('POST',sync,{'deleteIds':[str(uuid.uuid4())]*101,'ackIds':[]},headers=headers,expected=400)
 response=r.call('DELETE',target,token=admin)['data'];assert response['deleted'] is True and 'pendingSync' not in response
 r.call('DELETE',target,token=admin)
 assert 'pendingDeletes' not in r.call('GET',base,token=admin)['data']
 lookup={'recordIds':[done['id'],retry['id'],str(uuid.uuid4())]}
 for _ in range(2):
  result=r.call('POST',sync,lookup,headers=headers)['data']
  assert result['recordIds']==lookup['recordIds'] and result['deletedIds']==[done['id']]
 # No client acknowledgement is sent before deletion is final.
 stale=r.call('POST',report,{**done,'sequence':999},headers=headers)['data'];assert stale['deleted'] is True
 r.call('POST',sync,{'recordIds':['bad']},headers=headers,expected=400)
 r.call('POST',sync,{'recordIds':[str(uuid.uuid4())]*101},headers=headers,expected=400)
 r.call('POST',sync,{'recordIds':[],'machineCode':machine},headers=headers,expected=400)
 r.call('POST',sync,{'recordIds':[]},expected=403)
 with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
  list(executor.map(lambda i:r.call('DELETE',target,token=admin) if i%2 else r.call('POST',report,done,headers=headers),range(12)))
 other='FFFF-FFFF-FFFF-FFFF-FFFF-FFFF-FFFF-FFFF'
 r.sql(f"INSERT INTO server_update_records SELECT '{other}',attempt_id,sequence,status,package_name,payload,received_at FROM server_update_records WHERE machine_code='{machine}' AND attempt_id='{retry['id']}'")
 # Even an old signed client may no longer initiate cloud deletion.
 r.call('POST',sync,{'deleteIds':[retry['id']],'ackIds':[]},headers=headers,expected=403)
 r.call('DELETE',base+'/'+other+'/'+retry['id'],token=admin)
 assert r.call('POST',sync,{'recordIds':[retry['id']]},headers=headers)['data']['deletedIds']==[]
 r.call('DELETE',base+'/'+machine+'/'+retry['id'],token=admin)
 assert r.call('POST',sync,lookup,headers=headers)['data']['deletedIds']==[done['id'],retry['id']]
 # Compatibility-only transport acknowledgements from older installed versions.
 pulled=r.call('POST',sync,empty,headers=headers)['data'];assert done['id'] in pulled['deletedIds']
 r.call('POST',sync,{'deleteIds':[],'ackIds':[done['id']]},headers=headers)
 assert done['id'] in r.call('POST',sync,lookup,headers=headers)['data']['deletedIds']
 records=r.call('GET',base+'?machineCode='+machine,token=admin)['data']
 ids=[x['id'] for x in records['items']]
 ids += [x['id'] for x in r.call('GET',base+'?machineCode='+machine+'&page=2',token=admin)['data']['items']]
 assert done['id'] not in ids and retry['id'] not in ids
 r.ok('immediate cloud deletion without client ack, read-only reconciliation, offline/unknown records, old-client compatibility, late reports and machine isolation')
 batch=base+'/delete-failed'
 scope={'machineCode':machine,'package':'批删专用'}
 r.call('POST',batch,scope,expected=401,raw=True)
 r.call('POST',batch,scope,token=agent,expected=403)
 r.call('POST',batch,{**scope,'status':2},token=admin,expected=400)
 r.call('POST',batch,{'machineCode':'x'*40,'package':''},token=admin,expected=400)
 r.call('POST',batch,{},token=admin,expected=400)
 failed=[]
 for _ in range(25):
  item={**retry,'id':str(uuid.uuid4()),'packageName':'批删专用包'}
  r.call('POST',report,item,headers=headers);failed.append(item)
 # A same-named failed record owned by another server is outside this scope.
 r.sql(f"INSERT INTO server_update_records SELECT '{other}',attempt_id,sequence,status,package_name,payload,received_at FROM server_update_records WHERE machine_code='{machine}' AND attempt_id='{failed[0]['id']}'")
 protected=[]
 for status in (0,1,2):
  item={**entry,'id':str(uuid.uuid4()),'packageName':'批删专用包','status':status,'finishedAt':done['finishedAt'] if status==2 else None}
  r.call('POST',report,item,headers=headers);protected.append(item)
 different={**retry,'id':str(uuid.uuid4()),'packageName':'另外的包'};r.call('POST',report,different,headers=headers)
 changed={**retry,'id':str(uuid.uuid4()),'packageName':'批删专用包'};r.call('POST',report,changed,headers=headers)
 r.call('POST',report,{**changed,'sequence':2,'status':2},headers=headers)
 result=r.call('POST',batch,scope,token=admin)['data'];assert result['deletedCount']==25,result
 assert r.call('POST',batch,scope,token=admin)['data']['deletedCount']==0
 deleted=r.call('POST',sync,{'recordIds':[x['id'] for x in failed]+[x['id'] for x in protected]+[changed['id'],different['id']]},headers=headers)['data']['deletedIds']
 assert set(deleted)=={x['id'] for x in failed}
 assert r.call('GET',base+'?machineCode='+other,token=admin)['data']['total']==1
 assert r.call('POST',report,{**failed[0],'sequence':999},headers=headers)['data']['deleted'] is True
 # Parallel duplicate batches remain idempotent; no pagination limits the deletion.
 with concurrent.futures.ThreadPoolExecutor(max_workers=2) as executor:
  results=list(executor.map(lambda _:r.call('POST',batch,{'machineCode':'','package':''},token=admin)['data']['deletedCount'],range(2)))
 assert sum(results)==2,results
 assert r.call('GET',base+'?status=3',token=admin)['data']['total']==0
 assert r.call('GET',base+'?status=2',token=admin)['data']['total']>0
 assert r.call('GET',base+'?status=1',token=admin)['data']['total']>0
 r.ok('batch failed deletion across pages, admin-only, exact machine/package scope, status protection, duplicate/concurrent batches and tombstone sync')
 result=Path('/opt/license-server/backups/update-history-20260925/regression-result.json')
 result.parent.mkdir(parents=True,exist_ok=True)
 result.write_text(json.dumps(dict(passed=r.passed),ensure_ascii=False,indent=2))
finally:r.clean()
