"""Manual cleanup helper; not executed by the agent after automatic rejection."""
from pathlib import Path
import shutil

stage = Path('/opt/license-server-account-security-build-20261107')
assert stage.resolve() == Path('/opt/license-server-account-security-build-20261107')
if stage.exists():
    assert (stage / 'account-security-final-result.json').is_file()
    shutil.rmtree(stage)
for name in [
    'license-server-account-security-20261107.tar',
    'license-server-account-security-20261107-build.log',
    'license-server-account-security-20261107-final-build.log',
]:
    path = Path('/tmp') / name
    assert path.resolve().parent == Path('/tmp')
    path.unlink(missing_ok=True)
print('Removed this task build directory, temporary buildx, uploaded archive and build logs.')
script = Path(__file__)
if script.resolve() == Path('/tmp/license-account-security-cleanup-20261107.py'):
    script.unlink()
