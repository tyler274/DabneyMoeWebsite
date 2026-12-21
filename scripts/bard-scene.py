"""Build original, synthetic Studio test files in an empty output directory."""

import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import wave

scene = [
    ('narrator', 'neutral', 'A green light blinked inside the empty telescope.'),
    ('r1', 'suspicion', 'Who sent a signal from the bottom of the lake?'),
    ('r2', 'fear', 'Please, do not touch that little brass switch!'),
    ('r1', 'joy', 'Look, the stars are swimming back to shore!'),
    ('narrator', 'relief', 'The keeper gently closed the lid and let them sleep.'),
]
root = Path(sys.argv[1])
root.mkdir(parents=True, exist_ok=True)
if any(root.iterdir()):
    raise SystemExit('Choose an empty directory for the test recordings.')
cues = []
with wave.open(str(root / 'scene.wav'), 'wb') as output:
    for i, (role, mood, line) in enumerate(scene):
        voice = subprocess.check_output(['espeak-ng', '--stdout', '-s', '170', line])
        with wave.open(io.BytesIO(voice)) as clip:
            rate = clip.getframerate()
            if not i:
                output.setnchannels(clip.getnchannels())
                output.setsampwidth(clip.getsampwidth())
                output.setframerate(rate)
            start = round(output.tell() * 1000 / rate)
            output.writeframes(clip.readframes(clip.getnframes()))
            end = round(output.tell() * 1000 / rate)
            cues.append(dict(startMs=start, endMs=end, sourceId=f's{i}', sceneId='lake',
                             role=role, mood=mood, intensity=.88, uncertain=False, kind='source'))
            if i == 2:
                output.writeframes(bytes(rate * 2))

subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', root / 'scene.wav', '-c:a', 'aac',
                '-movflags', '+faststart', '-f', 'ipod', root / 'scene.m4b'], check=True)
for suffix in ['m4b', 'wav']:
    path = root / f'scene.{suffix}'
    with path.open('rb') as fp:
        digest = hashlib.file_digest(fp, 'sha256').hexdigest()
    seconds = subprocess.check_output(['ffprobe', '-v', 'error', '-show_entries', 'format=duration',
                                       '-of', 'csv=p=0', path])
    data = dict(version=1, edition='faithful', recordingSha256=digest,
                durationMs=round(float(seconds) * 1000), cues=cues)
    (root / f'{suffix}.performance.json').write_text(json.dumps(data))
    print(suffix, data['durationMs'], 'ms', digest)
