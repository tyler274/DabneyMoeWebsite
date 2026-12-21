// Optional argument: a Calibre Studio export folder. No network or devices.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createReadStream, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { followClock } from '../public/vtuber/studio/media/follow.js';
import { performanceTrack } from '../public/vtuber/studio/media/performance.js';

const folder = process.argv[2];
let digest = 'a'.repeat(64);
let track = { version: 1, recordingSha256: digest, edition: 'faithful', durationMs: 4000,
  cues: ['r1', 'r2', 'r1', 'narrator'].map((role, i) => ({ role, kind: 'source', sceneId: 's1',
    sourceId: `p${i}`, startMs: i * 1000, endMs: (i + 1) * 1000, mood: 'joy', intensity: 1, uncertain: false })) };
if (folder) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(join(folder, 'recording.m4b'))) hash.update(chunk);
  digest = hash.digest('hex');
  track = JSON.parse(readFileSync(join(folder, 'performance.json'), 'utf8'));
}
const local = performanceTrack(track, track.durationMs, digest);
const binding = { type: 'bind', digest, edition: track.edition, track };
const clock = followClock(() => {});
assert.throws(() => clock.receive({ ...binding, digest: 'b'.repeat(64) }, 0));
clock.receive(binding, 0);
let seq = 0;
for (const cue of track.cues) {
  const now = cue.startMs;
  const packet = { type: 'position', edition: track.edition, digest, seq: ++seq, ms: now, rate: 1.5, playing: true, mouth: .5 };
  clock.receive(packet, now);
  assert.equal(clock.sample(now).cue.role, cue.role);
  assert.equal(clock.sample(now + 40).positionMs, now + 60);
  assert.deepEqual(clock.sample(now + 40).face, local.at(now + 60).face);
  assert.equal(clock.sample(now + 40).speech.open, .5);
  assert.equal(clock.sample(now + 40, true).speech.open, 0);
  clock.receive({ ...packet, ms: 0, playing: false }, now + 50);
  clock.receive({ ...packet, digest: 'e'.repeat(64), seq: seq + 500, ms: 0 }, now + 60);
  assert.equal(clock.sample(now + 80).positionMs, now + 120);
  assert.equal(clock.sample(now + 150).speech.open, 0);
  assert.deepEqual(clock.sample(now + 350).face, {});
  clock.receive({ ...packet, seq: ++seq, playing: false, ms: 100 }, now + 380);
  assert.equal(clock.sample(now + 430).positionMs, 100);
  assert.equal(clock.sample(now + 430).speech.open, 0);
}
const study = 'c'.repeat(64);
clock.receive({ type: 'bind', edition: 'study', digest: study, track: null }, 10000);
clock.receive({ type: 'position', edition: 'study', seq: ++seq, digest: study, ms: 800, rate: 1, playing: true, mouth: .4 }, 10000);
assert.equal(clock.sample(10040).speech.open, .4);
assert.deepEqual(clock.sample(10040).face, {});
console.log('Verified local and paired clocks:', track.cues.length, 'cues,', track.durationMs, 'ms');
