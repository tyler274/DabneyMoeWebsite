#!/usr/bin/env bash
# Exercise the actual deployment archive. Bind the test port to loopback only.
set -euo pipefail
image=$(docker load -i server-image.tar.gz | awk '/^Loaded image: dabney-web:/ { print $3 }')
[[ $image == dabney-web:* ]]
container=$(docker run --rm -d -p 127.0.0.1::8080 "$image")
trap 'docker stop -t 2 "$container" >/dev/null' EXIT
origin="http://$(docker port "$container" 8080/tcp)"
[[ $origin == http://127.0.0.1:* ]]
curl --retry 10 --retry-connrefused --max-time 20 -fsS "$origin/vtuber/studio/" | cmp public/vtuber/studio/index.html -
python3 - "$origin" <<'PY'
from pathlib import Path
import sys
from urllib.request import urlopen

assets = list(Path('public/vtuber/studio').rglob('*'))
for asset in assets:
    if not asset.is_file() or asset.name == 'index.html':
        continue
    path = asset.relative_to('public')
    with urlopen(f'{sys.argv[1]}/{path}', timeout=20) as response:
        if response.status != 200 or response.read() != asset.read_bytes():
            sys.exit(f'Image content mismatch: {path}')
        if asset.suffix == '.wasm' and response.headers.get_content_type() != 'application/wasm':
            sys.exit(f'Wrong WASM MIME: {path}')
    print(f'Image matches {path}')
PY
