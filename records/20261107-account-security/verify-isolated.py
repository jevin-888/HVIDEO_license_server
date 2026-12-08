import importlib.util, json, os, subprocess
from pathlib import Path
stage=Path('/opt/license-server-account-security-build-20261107')
spec=importlib.util.spec_from_file_location('r',stage/'scripts/regression-test.py');r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
os.environ['HVIDEO_REGRESSION_IMAGE']='license-server:account-security-20261107'
r.clean();r.setup();r.start()
subprocess.run(['python3',str(stage/'scripts/account-security-regression.py')],check=True)
before=r.sql('SELECT COUNT(*) FROM login_records').strip()
peer=r.sql("SELECT ip FROM login_records WHERE username='test-admin' LIMIT 1").strip()
subprocess.run(['docker','rm','-f',r.CONTAINER],check=True,stdout=subprocess.DEVNULL)
with (r.ROOT/'server.env').open('a') as f:f.write('LOGIN_TRUSTED_PROXIES='+peer+'\n')
r.start()
assert r.sql('SELECT COUNT(*) FROM login_records').strip()==before
admin=r.login()['access_token']
found=None
for i in range(3):
 name='geo-provider-test-'+str(i)
 r.call('POST','/auth/login',{'username':name,'password':'incorrect'},expected=400,headers={'X-Forwarded-For':'1.1.1.1, 60.205.127.117'})
 row=r.call('GET','/api/admin/login-records?username='+name,token=admin)['data']['list'][0]
 assert row['ip']=='60.205.127.117',row
 if '中国' in row['region']:
  found=row;break
assert found, row
before=int(r.sql('SELECT COUNT(*) FROM login_records').strip())
backup=r.call('GET','/api/admin/backup',token=admin,raw=True)
r.call('POST','/api/admin/restore',backup,admin)
r.login()
assert int(r.sql('SELECT COUNT(*) FROM login_records').strip())>before
result={'trusted_proxy_peer':peer,'forwarded_ip':found['ip'],'region':found['region'],'migration_restart_keeps_audit':True,'business_restore_keeps_audit':True}
(stage/'geo-and-persistence-result.json').write_text(json.dumps(result,ensure_ascii=False,indent=2))
(stage/'account-security-final-result.json').write_bytes((r.ROOT/'account-security-result.json').read_bytes())
(stage/'isolated-service.log').write_bytes(subprocess.check_output(['docker','logs',r.CONTAINER],stderr=subprocess.STDOUT))
print('PASS trusted proxy public-IP geography and persistent audit:',json.dumps(result,ensure_ascii=False),flush=True)
r.clean()
