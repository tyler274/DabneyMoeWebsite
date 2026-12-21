"""Refresh the offline incremental digest used by the Studio recording worker."""

from base64 import b64decode
from hashlib import sha512
from io import BytesIO
from pathlib import Path
import tarfile
from urllib.request import urlopen

with urlopen('https://registry.npmjs.org/js-sha256/-/js-sha256-0.11.1.tgz', timeout=30) as response:
    package = response.read()
if sha512(package).digest() != b64decode(
    'o6WSo/LUvY2uC4j7mO50a2ms7E/EAdbP0swigLV+nzHKTTaYnaLIWJ02VdXrsJX0vGedDESQnLsOekr94ryfjg=='
):
    raise ValueError('Unexpected js-sha256 checksum')

with tarfile.open(fileobj=BytesIO(package)) as archive:
    license_text = archive.extractfile('package/LICENSE.txt').read()
    code = archive.extractfile('package/build/sha256.min.js').read()
    dest = Path(__file__).resolve().parents[1] / 'public/vtuber/studio/media/sha256.min.js'
    dest.write_bytes(b'/*\n' + license_text + b'\n*/\n' + code)
