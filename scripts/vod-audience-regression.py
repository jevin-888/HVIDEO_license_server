"""Real signed identities, isolated database and files; never changes live packages."""
import base64
import importlib.util
import json
import os
from pathlib import Path
import time
import uuid

spec = importlib.util.spec_from_file_location('regression', Path(__file__).with_name('regression-test.py'))
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
os.environ['HVIDEO_ISSUER_KEY_FILE'] = '/opt/license-server/secrets/server-license.key'
A = 'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222'
B = 'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-3333-4444'
C = 'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-5555-6666'
UNKNOWN = 'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-7777-8888'
base = '/api/admin/vod-updates'

def main():
    r.setup()
    try:
        # Seed before the new binary migrates: existing packages must remain global.
        r.sql("INSERT INTO vod_update_packages (id,package_name,package_type,version_code,status,created_at,updated_at) VALUES ('legacy','旧包','incremental',1,'published',1,1)")
        r.start()
        admin = r.login()['access_token']
        agent = r.login('agent-a')['access_token']
        now = int(time.time())
        proofs = {}
        for machine in (A, B, C):
            grant = dict(machineCode=machine, issuedAt=now, expiresAt=now+86400, venueName='隔离客户',
                         contact='测试', phone='000', address='隔离测试', terminalLimit=2,
                         license=dict(modules=['TV'], enabled_layers=[1], input_channel_count=1, usage_mode='buyout'),
                         cloudUpdate=dict(enabled=True, expiresAt=now+3600))
            issued = r.call('POST', '/api/admin/server-licenses', {'requestId':str(uuid.uuid4()), 'input':grant}, admin)['data']
            proofs[machine] = {'X-HVideo-Server-License': issued['content']}
        def catalog(machine):
            return r.call('GET', '/api/vod-updates/catalog', headers=proofs[machine])['data']
        assert [x['package']['id'] for x in catalog(C)] == ['legacy']
        assert r.sql("SELECT target_scope FROM vod_update_packages WHERE id='legacy'").strip() == 'all'
        payload = dict(package_name='限定包', package_type='incremental', version_code=2,
                       target_scope='servers', target_machines=[A.lower(), A, B])
        r.call('POST', base, payload, agent, 403)
        for bad in [dict(target_scope='bad'), dict(target_scope='servers', target_machines=[]),
                    dict(target_scope='servers', target_machines=[UNKNOWN]),
                    dict(target_scope='servers', target_machines=["' OR 1=1"]),
                    dict(target_scope='servers', target_machines='wrong'),
                    dict(target_scope='servers', target_machines=[True]),
                    dict(target_scope='all', target_machines=[A]),
                    dict(target_scope='servers', target_machines=[A]*501)]:
            r.call('POST', base, {**payload, **bad}, admin, 400, raw=True)
        pid = r.call('POST', base, payload, admin, 201)['data']
        package = next(x for x in r.call('GET', base, token=admin)['data'] if x['id']==pid)
        assert package['target_scope']=='servers' and package['target_machines']==[A, B]
        path = r.ROOT/'vod-updates'/'target test.hvideo'
        path.write_bytes(b'signed-audience-test')
        r.sql("INSERT INTO vod_update_files (id,package_id,file_role,file_name,storage_path,download_url,file_size,md5,import_status,created_at,updated_at) VALUES ('target-file','"+pid+"','video','target test.hvideo','/var/www/vod-updates/target test.hvideo','http://127.0.0.1:18080/vod-updates/target%20test.hvideo',20,REPEAT('0',32),'uploaded',1,1)")
        manifest = '/api/vod-updates/'+pid+'/manifest'
        file_url = '/vod-updates/target%20test.hvideo'
        r.call('GET', file_url, headers=proofs[A], expected=404, raw=True)
        r.call('POST', base+'/'+pid+'/publish', {}, admin)
        for machine in (A, B):
            assert [x['package']['id'] for x in catalog(machine)] == ['legacy', pid]
            assert r.call('GET', manifest, headers=proofs[machine])['data']['package']['id']==pid
            assert r.call('POST', '/api/vod-updates/check', {'current_version_code':1}, headers=proofs[machine])['hasUpdate']
            assert r.call('GET',file_url,headers=proofs[machine],raw=True)==b'signed-audience-test'
            assert r.call('GET',file_url,headers={**proofs[machine],'Range':'bytes=0-5'},expected=206,raw=True)==b'signed'
            r.call('HEAD',file_url,headers=proofs[machine],raw=True)
        assert [x['package']['id'] for x in catalog(C)]==['legacy']
        hidden = r.call('POST','/api/vod-updates/check',{'current_version_code':1},headers=proofs[C])
        assert hidden['hasUpdate'] is False and hidden['data'] is None
        for method in ('GET','HEAD'):
            r.call(method,manifest,headers=proofs[C],expected=404,raw=True)
            r.call(method,file_url,headers={**proofs[C],'Range':'bytes=0-2'},expected=404,raw=True)
        r.call('GET',file_url,token=agent,expected=403,raw=True)
        r.call('GET',file_url,expected=403,raw=True)
        forged=json.loads(base64.b64decode(proofs[C]['X-HVideo-Server-License']))
        forged['machineCode']=A
        forged=base64.b64encode(json.dumps(forged,separators=(',',':')).encode()).decode()
        r.call('GET',manifest,headers={'X-HVideo-Server-License':forged},expected=403,raw=True)
        assert [x['package']['id'] for x in r.call('GET','/api/vod-updates/catalog?machineCode='+A,headers=proofs[C])['data']]==['legacy']
        assert r.call('GET',file_url,token=admin,raw=True)==b'signed-audience-test'
        r.ok('global migration; validation; selected identities see/update/download/Range/HEAD, unselected hidden; forged identity and direct link denied')
        r.call('PATCH',base+'/'+pid,{'package_type':'base'},admin)
        assert r.call('GET','/api/vod-updates/base',headers=proofs[C])['data'] is None
        assert r.call('GET','/api/vod-updates/base',headers=proofs[A])['data']['id']==pid
        r.call('PATCH',base+'/'+pid,{'target_machines':[B]},admin)
        assert [x['package']['id'] for x in catalog(A)]==['legacy']
        r.call('GET',file_url,headers=proofs[A],expected=404,raw=True)
        r.call('PATCH',base+'/'+pid,{'description':'保留范围'},admin)
        current=next(x for x in r.call('GET',base,token=admin)['data'] if x['id']==pid)
        assert current['target_machines']==[B]
        r.call('PATCH',base+'/'+pid,{'target_scope':'all','target_machines':[]},admin)
        assert any(x['package']['id']==pid for x in catalog(C))
        r.call('PATCH',base+'/'+pid,{'target_scope':'servers','target_machines':[A]},admin)
        assert not any(x['package']['id']==pid for x in catalog(C))
        r.call('POST',base+'/'+pid+'/status',{'status':'archived'},admin)
        r.call('GET',file_url,headers=proofs[A],expected=404,raw=True)
        (r.ROOT/'vod-updates'/'unregistered.hvideo').write_bytes(b'private')
        r.call('GET','/vod-updates/unregistered.hvideo',headers=proofs[A],expected=404,raw=True)
        r.call('GET','/vod-updates/.incomplete/private.part',headers=proofs[A],expected=404,raw=True)
        r.ok('base selection, audience editing/preservation/removal, all-to-selected switch and archived/orphaned files blocked')
        r.tests()
    finally:
        r.clean()

if __name__=='__main__': main()
