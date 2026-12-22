#!/bin/sh
# Run from any directory. Content hashes avoid collisions and duplicate seeds.
set -eu
cd "$(dirname "$0")"
python3 - <<'PY'
import hashlib
from pathlib import Path

fixtures = Path('../crates/eikogram-emf-core/tests/fixtures')
targets = ('parse_records', 'roundtrip', 'parse_exact')
for target in targets:
    Path('corpus', target).mkdir(parents=True, exist_ok=True)
for family in ('emf', 'wmf', 'synth'):
    for path in sorted((fixtures / family).rglob('*')):
        if path.is_file() and path.suffix.lower() in ('.emf', '.wmf'):
            data = path.read_bytes()
            name = hashlib.sha256(data).hexdigest()
            for target in targets:
                Path('corpus', target, name).write_bytes(data)
PY
