"""Run with nix develop --command python3 scripts/stage-vtuber-tracking.py."""

import hashlib
import io
from pathlib import Path
import tarfile
from urllib.request import urlopen

DEST = Path(__file__).resolve().parents[1] / 'public/vtuber/studio/tracking/vendor'


def fetch(url, digest):
    with urlopen(url, timeout=90) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f'Unexpected contents of {url}')
    return data


bundle = fetch(
    'https://registry.npmjs.org/@mediapipe/tasks-vision/-/tasks-vision-0.10.35.tgz',
    '84597a25e13d123b5f4cbe768bb72e97a2c28c7a465f0ace287d8cbe5246bff0',
)
assets = {
    'face_landmarker.task': fetch(
        'https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task',
        '64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff',
    ),
    'pose_landmarker_lite.task': fetch(
        'https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_lite/float16/1/pose_landmarker_lite.task',
        '59929e1d1ee95287735ddd833b19cf4ac46d29bc7afddbbf6753c459690d574a',
    ),
    'LICENSE.txt': fetch(
        'https://www.apache.org/licenses/LICENSE-2.0.txt',
        'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30',
    ),
}
with tarfile.open(fileobj=io.BytesIO(bundle)) as archive:
    for name in ['vision_bundle.mjs', 'wasm/vision_wasm_module_internal.js', 'wasm/vision_wasm_module_internal.wasm']:
        assets[Path(name).name] = archive.extractfile('package/' + name).read()

DEST.mkdir(exist_ok=True, parents=True)
for name, data in assets.items():
    (DEST / name).write_bytes(data)
