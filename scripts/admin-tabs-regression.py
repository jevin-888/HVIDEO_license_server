"""Verify the compiled admin renderer and legacy page redirects in an isolated server."""
import importlib.util,json,urllib.request,urllib.error
from pathlib import Path
spec=importlib.util.spec_from_file_location('r',Path(__file__).with_name('regression-test.py'))
r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
class NoRedirect(urllib.request.HTTPRedirectHandler):
 def redirect_request(self,*args,**kwargs):return None
r.setup()
try:
 r.start()
 html=r.call('GET','/admin',raw=True).decode()
 for marker in ['SERVER_LICENSE_PANEL','SERVER_UPDATE_PANEL','SERVER_PANEL_STYLES','SERVER_PANEL_SCRIPTS']:assert marker not in html
 for marker in ['id="panel-server-licenses"','id="license-form"','id="history-rows"','window.showAdminTab=showTab;']:assert marker in html
 assert '<iframe' not in html
 for path,location in [('/server-licenses','/admin#server-licenses'),('/server-updates','/admin#server-updates'),('/server-updates?machineCode=AAAA-BBBB','/admin?machineCode=AAAA-BBBB#server-updates')]:
  try:urllib.request.build_opener(NoRedirect).open(r.BASE+path)
  except urllib.error.HTTPError as e:assert e.code==307 and e.headers['Location']==location
  else:raise AssertionError('Expected redirect')
 r.ok('compiled unified admin panels and backward-compatible redirects retain machine filter')
 admin=r.login()['access_token'];agent=r.login('agent-a')['access_token']
 for path in ['/api/admin/server-licenses','/api/admin/server-registrations','/api/admin/server-update-records']:
  r.call('GET',path,expected=401,raw=True);r.call('GET',path,token=agent,expected=403);assert r.call('GET',path,token=admin)['code']==0
 r.ok('server admin API access control preserved')
 Path('/opt/license-server/backups/admin-unified-tabs-20260925/regression-result.json').write_text(json.dumps(dict(passed=r.passed),ensure_ascii=False,indent=2))
finally:r.clean()
