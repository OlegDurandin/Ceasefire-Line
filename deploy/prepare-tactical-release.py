#!/usr/bin/env python3
"""Package client/dist-tactical (npm run build:tactical) as one release (T-UI-03, T-TECH-01).

The release ID is the build time and the git commit: <YYYYmmddTHHMMSSZ>-<sha12>.
release.json carries the full commit SHA, the time, the file hashes and the
artifact hash; it is added to the archive next to the built files. A dirty
working tree is refused (the release must match a commit) unless
CEASEFIRE_ALLOW_DIRTY=1, and then release.json says so.
Prints {"release": ..., "archive": ...} as JSON.
"""
import hashlib
import json
import os
import pathlib
import subprocess
import tarfile
import tempfile
from datetime import datetime, timezone

root = pathlib.Path(__file__).resolve().parents[1]
dist = root / 'client' / 'dist-tactical'
files = sorted(p for p in dist.rglob('*') if p.is_file())
if not (dist / 'index.html').is_file() or not any(p.suffix == '.wasm' for p in files):
    raise SystemExit('Build first: cd client && npm run wasm && npm run build:tactical (index.html and WASM required)')
if (dist / 'release.json').exists():
    raise SystemExit('dist-tactical already has release.json; rebuild it')


def git(*args: str) -> str:
    return subprocess.run(['git', '-C', str(root), *args], check=True, capture_output=True, text=True).stdout.strip()


commit = git('rev-parse', 'HEAD')
dirty = bool(git('status', '--porcelain', '--untracked-files=no'))
if dirty and os.environ.get('CEASEFIRE_ALLOW_DIRTY') != '1':
    raise SystemExit('Uncommitted changes: commit first (or CEASEFIRE_ALLOW_DIRTY=1 for a test release)')
checksums = {p.relative_to(dist).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in files}
digest = hashlib.sha256(json.dumps(checksums, sort_keys=True).encode()).hexdigest()
now = datetime.now(timezone.utc)
release = now.strftime('%Y%m%dT%H%M%SZ') + '-' + commit[:12]
folder = pathlib.Path(tempfile.mkdtemp(prefix='ceasefire-deploy-'))
manifest = folder / 'release.json'
manifest.write_text(
    json.dumps(
        {
            'release': release,
            'version': commit,
            'dirty': dirty,
            'built_at': now.strftime('%Y-%m-%dT%H:%M:%SZ'),
            'artifact_sha256': digest,
            'files': checksums,
        },
        indent=2,
    )
    + '\n'
)
archive = folder / 'site.tar.gz'
with tarfile.open(archive, 'w:gz') as bundle:
    for p in files:
        bundle.add(p, arcname=p.relative_to(dist).as_posix(), recursive=False)
    bundle.add(manifest, arcname='release.json')
print(json.dumps({'release': release, 'archive': str(archive)}))
