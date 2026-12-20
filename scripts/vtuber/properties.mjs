import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { timeline, neutral } from '../../public/vtuber/studio/tracking/pose.js';

const seed = Number(process.env.VT_SEED ?? 513);
const cases = Number(process.env.VT_CASES ?? 256);
assert(Number.isInteger(seed) && Number.isInteger(cases) && cases > 0 && cases <= 100000);
let random = seed;
const next = n => ((random = (Math.imul(random, 1664525) + 1013904223) >>> 0) >>> 8) % n;
const load = name => fs.readFileSync(new URL(`../../public/vtuber/studio/media/${name}`, import.meta.url), 'utf8');
const step = vm.runInNewContext(load('media.js').match(/function recordingStep\([^]*?\n\}/)[0] + '\nrecordingStep');
// Exercise the production timestamp and PCM branches with a bounded, in-memory
// codec sink. The separate browser codec test covers real FLAC round trips.
const sink = [];
const scope = { self: { location: {href:'http://localhost/'} }, URL, importScripts() {}, postMessage() {},
  Flac: { isReady: () => true, create_libflac_encoder: () => 1, init_encoder_stream: () => 0,
    FLAC__stream_encoder_process_interleaved(_, pcm) { sink.push(...pcm); return true; } } };
const worker = new vm.Script(load('flac-worker.js'));
function check([rate, count, delta, level, channels]) {
  sink.length = 0;
  worker.runInNewContext({...scope});
  let closed = 0;
  for (const timestamp of [0, delta]) {
    const frame = {sampleRate: rate, timestamp, numberOfFrames: count, numberOfChannels: channels,
      copyTo(data) { data.fill(level / 32768); }, close() { closed++; }};
    scope.self.onmessage({data:{frame}});
  }
  assert.equal(closed, 2);
  const gap = Math.round(delta * rate / 1e6) - count;
  const silence = gap > rate * 0.025 ? gap : 0;
  assert.equal(sink.length, count * 2 + silence);
  const want = Math.min(32767, Math.max(-32768, level));
  assert(sink.every((v, i) => v === (i >= count && i < count + silence ? 0 : want)));
}

let state = 0;
for (let i = 0; i < cases; i++) {
  const event = next(5), current = next(3) !== 0;
  const target = current ? (event === 3 ? 3 : event === state ? state + 1 : state) : state;
  assert.equal(step(state, event, current), target, `seed=${seed}, step=${i}`);
  state = target === 3 ? 0 : target;
  const clock = timeline(), time = next(100000), delay = 1 + next(1000);
  clock.push(time, {...neutral, yaw: 25, blinkR: 1});
  assert.deepEqual(clock.sample(time + delay - 1, delay), neutral);
  const face = clock.sample(time + delay + next(100), delay);
  assert(face.yaw > 0 && face.blinkR > 0 && face.blinkL === 0);
  assert.deepEqual(clock.sample(time + delay + 3000, delay), neutral);
  const input = [[8000, 44100, 48000][next(3)], 1 + next(256), next(100000), next(131072)-65536, 1+next(2)];
  try { check(input); } catch (error) {
    for (const [key, low] of [8000, 1, 0, 0, 1].entries()) {
      const smaller = input.with(key, low);
      try { check(smaller); } catch { input[key] = low; }
    }
    fs.mkdirSync('target/failures', {recursive:true});
    fs.writeFileSync('target/failures/media.json', JSON.stringify({seed, i, input}));
    throw error;
  }
}
console.log(`Passed ${cases} recording, pose timing and PCM cases, seed ${seed}`);
