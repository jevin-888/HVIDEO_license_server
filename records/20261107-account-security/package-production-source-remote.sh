#!/bin/bash
set -eu
stage=/tmp/license-server-source-package-20261108
root="$stage/license-server"
test ! -e "$stage"
mkdir -p "$root"
cd /opt/license-server
for directory in src tests scripts docs examples; do
  test -d "$directory"
  cp -a "$directory" "$root/"
done
files=(Cargo.toml Cargo.lock Dockerfile .dockerignore docker-compose.yml docker-compose.host-mysql.yml README.md .env.example deploy-full.ps1 deploy-incremental.ps1 backup-remote.ps1 backup.sh build_remote.sh migrate_dict.ps1 migrate_remote.sh restore-backup.sh verify_legacy_fix.ps1 daemon-mirror.json)
for file in "${files[@]}"; do
  test -f "$file"
  cp -p "$file" "$root/"
done
python3 - "$root" <<'PY'
from pathlib import Path
import hashlib, json, subprocess, sys
root = Path(sys.argv[1])
manifest = {}
for path in sorted(root.rglob('*')):
    if path.is_file():
        manifest[path.relative_to(root).as_posix()] = hashlib.sha256(path.read_bytes()).hexdigest()
result = {
    'source': '/opt/license-server',
    'image': 'license-server:cloud-material-category-20261107',
    'image_id': subprocess.check_output(['docker', 'inspect', 'license-server-license-server-1', '--format', '{{.Image}}'], text=True).strip(),
    'file_count': len(manifest),
    'sha256': manifest,
}
(root / 'SOURCE-MANIFEST.json').write_text(json.dumps(result, ensure_ascii=False, indent=2) + '\n')
(root / 'SOURCE-MANIFEST.sha256').write_text(hashlib.sha256((root / 'SOURCE-MANIFEST.json').read_bytes()).hexdigest() + '  SOURCE-MANIFEST.json\n')
(root / 'PACKAGE-README.txt').write_text(
    'HVideo License Server production source snapshot\n'
    'Exported 2026-11-08 from /opt/license-server on 60.205.127.117.\n'
    'Running Docker image: license-server:cloud-material-category-20261107.\n\n'
    'Contains Rust service source, UI assets, project scripts, tests, docs, examples, Cargo lockfiles and container/deployment definitions.\n'
    'Excludes Git internals, environment secrets, database/backups, credentials, media libraries, build caches and generated binaries.\n'
    'See SOURCE-MANIFEST.json for the SHA256 of every packaged source file and the production image identity.\n'
)
PY
cd "$stage"
tar -czf /tmp/license-server-cloud-source-20261108.tar.gz license-server
sha256sum /tmp/license-server-cloud-source-20261108.tar.gz
ls -lh /tmp/license-server-cloud-source-20261108.tar.gz
