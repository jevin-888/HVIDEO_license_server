#!/usr/bin/env python3
"""Exercise retention against a dedicated disposable schema, never the license database."""
import os
import json
from pathlib import Path
import secrets
import subprocess
import tempfile

ROOT = Path('/opt/license-server')
DB = 'license_retention_test_20261120'

def sql(query):
    return subprocess.check_output(['mysql', '--batch', '--skip-column-names'], input=query, text=True)

def main():
    assert ROOT.joinpath('Cargo.toml').is_file()
    assert DB != 'license'
    if sql(f"SELECT SCHEMA_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME='{DB}';").strip():
        raise RuntimeError('Test schema exists; refusing to reuse it')
    if sql(f"SELECT User FROM mysql.user WHERE User='{DB}';").strip():
        raise RuntimeError('Test user exists; refusing to reuse it')
    password = secrets.token_hex(32)
    try:
        sql(f"CREATE DATABASE {DB} CHARACTER SET utf8mb4; CREATE USER '{DB}'@'127.0.0.1' IDENTIFIED BY '{password}'; GRANT ALL ON {DB}.* TO '{DB}'@'127.0.0.1';")
        with tempfile.TemporaryDirectory(prefix='license-retention-test-') as scratch:
            scratch = Path(scratch)
            secret = scratch / 'database-url'
            secret.write_text(f'mysql://{DB}:{password}@127.0.0.1:3306/{DB}')
            os.chmod(secret, 0o600)
            production = ROOT.joinpath('Dockerfile').read_text()
            source = production.split('# Keep the production-tested client ABI.')[0]
            # Use the same client ABI as the running service, including SELECT string decoding.
            client_install = production[production.index('RUN curl --fail'):production.index('# 运行阶段')].strip()
            client_install += ' && dpkg -i /tmp/libmariadb3.deb\n\n'
            source = source.replace('RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/app/target cargo test --release --locked && cargo build --release --locked && cp target/release/license-server /app/license-server',
                client_install + 'RUN --mount=type=secret,id=retention_db --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/app/target RETENTION_TEST_DATABASE_URL="$(cat /run/secrets/retention_db)" cargo test --release --locked maintenance::tests -- --ignored --nocapture')
            dockerfile = scratch / 'Dockerfile'
            dockerfile.write_text(source)
            compose = scratch / 'compose.json'
            compose.write_text(json.dumps({
                'services': {'retention-test': {
                    'image': 'license-server-retention-test:20261120',
                    'build': {'context': str(ROOT), 'dockerfile': str(dockerfile),
                              'network': 'host', 'secrets': ['retention_db']}}},
                'secrets': {'retention_db': {'file': str(secret)}}}))
            subprocess.run(['docker', 'compose', '-p', 'license-retention-test',
                '-f', str(compose), 'build'], check=True)
    finally:
        sql(f"DROP DATABASE IF EXISTS {DB}; DROP USER IF EXISTS '{DB}'@'127.0.0.1';")
    print('PASS retention with real MySQL; isolated schema, user and temporary files cleaned')

if __name__ == '__main__':
    main()
