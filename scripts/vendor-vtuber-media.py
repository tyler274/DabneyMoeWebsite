"""Refresh the self-hosted libflacjs WASM build and its license notices."""

import base64
import hashlib
import io
from pathlib import Path
import tarfile
from urllib.request import urlopen

DEST = Path(__file__).resolve().parents[1] / 'public/vtuber/studio/media'


def fetch(url, digest):
    with urlopen(url, timeout=30) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f'Unexpected checksum for {url}')
    return data


with urlopen('https://registry.npmjs.org/libflacjs/-/libflacjs-5.6.0.tgz', timeout=30) as response:
    package = response.read()
if hashlib.sha512(package).digest() != base64.b64decode(
    'ev9pJxcPEkUdQDBd5ywPHEtYe9mGlzLaNwj+sS32IpiOTPnCYQsCPZLR95dAYXix24UICJJwld4D/tZrR0RFbw=='
):
    raise ValueError('Unexpected libflacjs checksum')

DEST.mkdir(parents=True, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(package)) as archive:
    for suffix in ('js', 'wasm'):
        name = f'libflac.min.wasm.{suffix}'
        (DEST / name).write_bytes(archive.extractfile('package/dist/' + name).read())
    license_js = archive.extractfile('package/LICENSE').read()

license_flac = fetch('https://raw.githubusercontent.com/xiph/flac/1.3.4/COPYING.Xiph',
                     'fa27cb11f13f97b0c5f3ff363b1e2610c6efe87ed175779cb2a78e44eb19d34c')
license_ogg = fetch('https://raw.githubusercontent.com/xiph/ogg/v1.3.6/COPYING',
                    'd2ab5758336489da61c12cc5bb757da5339c4ae9001f9bb0562b4370249af814')
(DEST / 'codec-licenses.txt').write_bytes(b'libflacjs 5.6.0\n' + license_js +
    b'\nlibFLAC\n' + license_flac + b'\nlibogg\n' + license_ogg)
