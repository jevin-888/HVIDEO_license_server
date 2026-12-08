#!/usr/bin/env python3
"""Run only against regression-test.py's disposable database/container."""
import importlib.util
import json
import secrets
from pathlib import Path
from urllib.parse import urlencode

spec = importlib.util.spec_from_file_location('regression', Path(__file__).with_name('regression-test.py'))
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
assert r.DB == 'license_regression_20260923' and r.BASE == 'http://127.0.0.1:18080'

def records(token, **query):
    return r.call('GET', '/api/admin/login-records?' + urlencode(query), token=token)['data']

def main():
    password = (r.ROOT / 'login-password').read_text()
    admin_login = r.login()
    admin = admin_login['access_token']
    second = r.login()
    agent = r.login('agent-a')['access_token']
    r.call('GET', '/api/admin/login-records', expected=401)
    r.call('GET', '/api/admin/login-records', token=agent, expected=403)
    r.call('POST', '/auth/change-password', {}, expected=401)
    r.ok('password change and audit require authentication; agents cannot read audit')
    spoof = '8.8.8.8'
    r.call('POST', '/auth/login', {'username': 'test-admin', 'password': 'incorrect'}, expected=400,
           headers={'X-Forwarded-For': spoof, 'User-Agent': '<script>untrusted-client</script>'})
    r.call('POST', '/auth/login', {'username': 'missing-account', 'password': 'incorrect'}, expected=400)
    r.sql("UPDATE users SET status='inactive' WHERE id='disabled-user'")
    r.call('POST', '/auth/login', {'username': 'disabled-user', 'password': password}, expected=400)
    audit = records(admin, username='test-admin', outcome='invalid_credentials')
    assert audit['total'] == 1 and len(audit['list']) == 1
    row = audit['list'][0]
    assert row['ip'] != spoof and row['region'] == '内网/保留地址'
    assert row['user_agent'] == '<script>untrusted-client</script>'
    assert row['created_at'] > 0 and row['role'] == 'admin'
    assert records(admin, username='missing-account')['list'][0]['user_id'] is None
    assert records(admin, username='disabled-user')['list'][0]['outcome'] == 'disabled'
    r.sql("UPDATE users SET status='active' WHERE id='disabled-user'")
    assert records(admin, ip=row['ip'])['total'] >= 6
    r.call('GET', '/api/admin/login-records?outcome=not-valid', token=admin, expected=400)
    page = records(admin, page=2, page_size=2)
    assert page['page'] == 2 and page['page_size'] == 2 and len(page['list']) == 2
    assert records(admin, username="test-admin' OR 1=1 --")['total'] == 0
    assert not any('password' in k or 'token' in k for k in row)
    r.ok('success/unknown/wrong-password/disabled records, peer IP anti-spoofing, filters and pagination')
    before = r.sql('SELECT COUNT(*) FROM auth_sessions').strip()
    r.sql('RENAME TABLE login_records TO login_records_audit_failure_test')
    try:
        r.call('POST', '/auth/login', {'username': 'test-admin', 'password': password}, expected=500, raw=True)
        assert r.sql('SELECT COUNT(*) FROM auth_sessions').strip() == before
    finally:
        r.sql('RENAME TABLE login_records_audit_failure_test TO login_records')
    r.ok('audit write failure rolls back the new login session')
    for old, new in [('incorrect', 'valid-new-password'), (password, password),
                     (password, 'short'), (password, 'x' * 73), (password, ' ' * 8),
                     (password, '密' * 25)]:
        r.call('POST', '/auth/change-password', {'current_password': old, 'new_password': new}, admin, 400)
    r.call('GET', '/api/agent/info', token=admin)
    changed = secrets.token_hex(18)
    r.call('POST', '/auth/change-password', {'current_password': password, 'new_password': changed}, admin)
    for session in [admin_login, second]:
        r.call('GET', '/api/agent/info', token=session['access_token'], expected=401)
        r.call('POST', '/auth/refresh', {'refresh_token': session['refresh_token']}, expected=401)
    assert r.sql("SELECT COUNT(*) FROM auth_sessions WHERE user_id='test-admin'").strip() == '0'
    r.call('POST', '/auth/login', {'username': 'test-admin', 'password': password}, expected=400)
    new_session = r.call('POST', '/auth/login', {'username': 'test-admin', 'password': changed})['data']
    r.call('GET', '/api/agent/info', token=new_session['access_token'])
    r.call('GET', '/api/agent/info', token=agent)
    r.call('POST', '/auth/change-password', {'current_password': changed, 'new_password': password}, new_session['access_token'])
    r.login()
    r.ok('admin changes password; all old access/refresh sessions revoked; new credentials work; other users unaffected')
    (r.ROOT / 'account-security-result.json').write_text(json.dumps({'passed': r.passed, 'total': len(r.passed)}, indent=2))

if __name__ == '__main__':
    main()
