import assert from 'node:assert/strict';
import { performanceTrack } from '../public/vtuber/studio/media/performance.js';

const digest = 'a'.repeat(64);
function turn(role, startMs, endMs, mood = 'joy') {
  return { role, startMs, endMs, mood, sourceId: `s${startMs}`, sceneId: 'a', kind: 'source', uncertain: false, intensity: .9 };
}
const data = { version: 1, edition: 'faithful', durationMs: 10000, recordingSha256: digest, cues: [
  turn('a', 200, 2000, 'suspicion'), turn('b', 2000, 3600, 'fear'), turn('a', 4600, 6100),
  turn('b', 6100, 6160), turn('narrator', 6160, 8000, 'relief'), turn('a', 8000, 10000),
] };
const { at } = performanceTrack(data, 10000, digest);
const opaque = performanceTrack({ ...data, cues: data.cues.map((cue, i) => ({
  ...cue, role: i % 2 ? '__proto__' : 'r:a/1', sceneId: i < 2 ? 'constructor' : 'B',
})) }, 10000, digest);
assert.deepEqual(opaque.sceneIds, ['constructor', 'B']);
assert.ok(opaque.at(700).face.yaw < 0 && opaque.at(2300).face.yaw > 0);
assert.equal(opaque.at(199).sceneId, undefined);
assert.equal(opaque.at(4600, true).sceneId, 'B');
assert.equal(opaque.at(4599).sceneId, 'constructor');
assert.equal(at(199).cue, null);
assert.equal(at(2000).cue.role, 'b');
assert.equal(at(3600).cue, null);
assert.equal(at(10000).cue, null);
const a = at(700).face, b = at(2400).face;
assert.ok(a.yaw < 0 && b.yaw > 0 && a.bodyYaw < 0 && b.bodyYaw > 0 && a.gazeX < 0 && b.gazeX > 0);
assert.ok(a.browL > a.browR && b.browL === b.browR);
assert.ok(a.armL && !b.armR && !at(5000).face.armL && at(8500).face.armL);
assert.equal(at(3700).face.yaw, b.yaw);
assert.equal(at(4499).face.yaw, 0);
assert.equal(at(5000).face.yaw, a.yaw);
assert.ok(at(5000).face.smile > a.smile);
assert.ok(at(6159).face.yaw < 0, 'short interjection must not snap to opposite profile');
assert.equal(at(6900).face.yaw, 0);
assert.deepEqual(at(700).face, a, 'rewinding must give the same pose');
assert.deepEqual(at(700, true).face, {});
for (const change of [{ uncertain: true }, { kind: 'warning' }, { kind: 'commentary' }]) {
  const track = performanceTrack({ ...data, edition: 'study', cues: [{ ...data.cues[0], ...change }] }, 10000, digest);
  const face = track.at(700).face;
  assert.ok(!face.yaw && face.browL < .1 && !face.armL);
}
for (const change of [{ durationMs: 9900 }, { version: 2 }, { recordingSha256: digest.toUpperCase() },
  { edition: 'other' }, { cues: [] }, { cues: [...data.cues].reverse() }]) {
  assert.throws(() => performanceTrack({ ...data, ...change }, 10000, digest));
}
for (const change of [{ startMs: 1999 }, { endMs: 10001 }, { endMs: 2000 }, { startMs: 2000.5 },
  { role: '' }, { sceneId: null }, { sourceId: 12 }, { mood: 'constructor' }, { intensity: 1.1 },
  { intensity: '0' }, { uncertain: 1 }, { kind: 'aside' }]) {
  assert.throws(() => performanceTrack({ ...data, cues: [data.cues[0], { ...data.cues[1], ...change }] }, 10000, digest));
}
console.log('Performance validation, seeks, silent beat, gestures, return to narrator and reduced motion passed.');
