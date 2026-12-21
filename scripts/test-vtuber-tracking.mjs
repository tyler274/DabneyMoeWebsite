// Node 22+, playwright-core and CHROMIUM pointing to a Chromium executable.
// The NASA portrait of Eileen Collins is public domain. Only the test server
// downloads it, before Chromium starts. Use --synthetic for an offline drawn face.
// No microphone or physical camera.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { neutral, timeline, unpack } from '../public/vtuber/studio/tracking/pose.js';

const motion = timeline();
motion.push(10, { ...neutral, yaw: 25, blinkL: 1, browR: 1 });
assert.deepEqual(motion.sample(509, 500), neutral);
const wink = motion.sample(600, 500);
assert(wink.blinkL > 0.9 && wink.blinkR === 0 && wink.yaw > 15 && wink.browR > 0.7);
assert(motion.sample(950, 500).yaw < 1);
assert(!motion.calibrate(960));
motion.push(1000, { ...neutral, smile: 0.5 });
assert(motion.calibrate(1001));
motion.push(1010, { ...neutral, smile: 0.5 });
assert.deepEqual(motion.sample(1011, 0), neutral);
const mirrored = unpack({
  facialTransformationMatrixes: [{ data: [1, 0, 0, 0, 0, 1, 0, 0, -0.5, 0, 0.866] }],
  faceBlendshapes: [{ categories: [{ categoryName: 'eyeBlinkRight', score: 1 }, { categoryName: 'eyeBlinkLeft', score: 0 }] }],
});
assert(mirrored.blinkL === 1 && mirrored.blinkR === 0 && mirrored.yaw > 29);
assert.equal(mirrored.bodyVisible, 0);
assert.equal(mirrored.faceVisible, 1);
assert.equal(unpack(null, null), null);
const face = (left, right) => ({
  facialTransformationMatrixes: [{ data: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] }],
  faceBlendshapes: [{ categories: [
    { categoryName: 'eyeBlinkRight', score: left }, { categoryName: 'eyeBlinkLeft', score: right },
    { categoryName: 'eyeLookOutRight', score: 0.75 }, { categoryName: 'eyeLookInLeft', score: 0 },
    { categoryName: 'eyeLookOutLeft', score: 0 }, { categoryName: 'eyeLookInRight', score: 0 },
    { categoryName: 'jawOpen', score: 0.6 },
  ] }],
});
for (const [left, right] of [[1, 0], [0, 1], [1, 1]]) {
  const eyes = timeline();
  eyes.push(0, unpack(face(0.1, 0.2)));
  assert(eyes.calibrate(1));
  eyes.sample(2, 0);
  eyes.push(10, unpack(face(left || 0.1, right || 0.2)));
  const output = eyes.sample(210, 100);
  assert(Math.abs(output.blinkL - left) < 0.001 && Math.abs(output.blinkR - right) < 0.001);
  assert.equal(output.smile, 0);
}
console.log('PASS delayed head turn, calibrated left/right winks, blink and stale decay');

const landmark = (x, y, z) => ({ x, y, z, visibility: 1 });
const rest = Array.from({ length: 33 }, () => landmark(0, 0, 0));
for (const [side, sign] of [[0, 1], [1, -1]]) {
  rest[11 + side] = landmark(sign * 0.18, -0.45, -0.05);
  rest[13 + side] = landmark(sign * 0.28, -0.20, -0.04);
  rest[15 + side] = landmark(sign * 0.32, 0.02, -0.03);
  rest[19 + side] = landmark(sign * 0.34, 0.08, -0.02);
  rest[23 + side] = landmark(sign * 0.10, 0, 0);
}
const body = points => ({ worldLandmarks: [points] });
const baseline = unpack(null, body(rest));
assert.equal(baseline.bodyVisible, 1);
assert.equal(baseline.faceVisible, 0);
const lost = structuredClone(rest);
lost[12].visibility = 0.1;
assert.equal(unpack(null, body(lost)), null);
assert.equal(unpack(face(1, 0), body(lost)).blinkL, 1);
const rad = Math.PI / 6;
const turned = unpack(null, body(rest.map(({ x, y, z }) => landmark(
  x * Math.cos(rad) + z * Math.sin(rad), y, -x * Math.sin(rad) + z * Math.cos(rad),
))));
assert(Math.abs(turned.bodyYaw - 30) < 0.01);
for (const [side, sign, arm, other] of [[1, -1, 'armL', 'armR'], [0, 1, 'armR', 'armL']]) {
  const points = structuredClone(rest);
  points[13 + side] = landmark(sign * 0.42, -0.45, -0.05);
  points[15 + side] = landmark(sign * 0.62, -0.45, -0.05);
  points[19 + side] = landmark(sign * 0.70, -0.45, -0.04);
  const track = timeline();
  track.push(0, baseline);
  assert(track.calibrate(1));
  track.sample(2, 0);
  track.push(100, turned);
  const turn = track.sample(300, 0);
  assert(turn.bodyYaw > 29);
  assert.deepEqual(turn[arm], neutral[arm], 'rigid torso turns must not rotate the arm twice');
  track.push(350, unpack(face(1, 0), body(points)));
  const lift = track.sample(550, 0);
  assert(-sign * lift[arm].upper[2] > 40);
  assert.deepEqual(lift[other], neutral[other]);
  assert(lift.gazeX > 0.7 && lift.open > 0.55 && lift.blinkL > 0.99);
  track.push(1000, unpack(null, body(points)));
  const noFace = track.sample(1100, 0);
  assert(noFace.blinkL < 0.01 && noFace.bodyVisible > 0.99);
  points[15 + side].visibility = 0;
  track.push(1350, unpack(null, body(points)));
  const occluded = track.sample(1550, 0);
  assert(occluded.bodyVisible > 0.99 && Math.hypot(...occluded[arm].upper) < 0.1);
  track.push(2050, unpack(face(0, 1)));
  const noBody = track.sample(2150, 0);
  assert(noBody.blinkR > 0.99 && noBody.bodyVisible < 0.01);
  track.push(2400, baseline);
  const reacquired = track.sample(2600, 0);
  assert(reacquired.bodyVisible > 0.99);
  assert.deepEqual(reacquired[arm], neutral[arm]);
  assert.deepEqual(track.sample(5000, 0), neutral);
}
console.log('PASS gaze, jaw, torso turn, mirrored arms, occlusion and independent loss/reacquisition');
if (process.argv.includes('--unit')) process.exit(0);

const require = createRequire(import.meta.url);
const { chromium } = require('playwright-core');
const synthetic = process.argv.includes('--synthetic');
const portrait = synthetic ? null : process.env.PORTRAIT ? await readFile(process.env.PORTRAIT) : execFileSync('curl', ['-fsSL', 'https://raw.githubusercontent.com/scikit-image/scikit-image/v0.24.0/skimage/data/astronaut.png']);
if (!synthetic) assert.equal(createHash('sha256').update(portrait).digest('hex'), '88431cd9653ccd539741b555fb0a46b61558b301d4110412b5bc28b5e3ea6cb5');
const directory = new URL('../public/vtuber/studio/tracking/', import.meta.url);
const bindings = process.env.VT_TRACKING_BINDINGS
  ? pathToFileURL(`${process.env.VT_TRACKING_BINDINGS}/`) : new URL('../', directory);
const server = createServer(async (req, res) => {
  if (req.url === '/') return res.end('<!doctype html><section></section><canvas></canvas>');
  if (req.url === '/portrait.png') return res.end(portrait);
  if (/^\/(vendor\/)?[\w.-]+\.(m?js|wasm|task)$/.test(req.url)) {
    const mime = req.url.endsWith('wasm') ? 'application/wasm' : req.url.endsWith('js') ? 'text/javascript' : 'application/octet-stream';
    res.setHeader('Content-Type', mime);
    const base = ['/renderer.js', '/renderer_bg.wasm'].includes(req.url) ? bindings : directory;
    return res.end(await readFile(new URL(req.url.slice(1), base)));
  }
  res.writeHead(404).end();
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;
let browser;
try {
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM, args: ['--use-fake-device-for-media-stream'] });
  const page = await browser.newPage();
  const unexpected = [];
  const models = new Set();
  await page.context().route('**/*', route => {
    const request = route.request();
    if (request.url().startsWith(origin + '/') && request.method() === 'GET') {
      const path = new URL(request.url()).pathname;
      if (path.endsWith('.task')) models.add(path);
      return route.continue();
    }
    unexpected.push(request.url());
    return route.abort();
  });
  page.on('pageerror', error => {
    console.error(error);
    unexpected.push(error.message);
  });
  page.on('console', msg => console.log(msg.text()));
  await page.goto(origin);
  await page.evaluate(async syntheticFace => {
    const { mount } = await import('./tracking.js');
    const portrait = new Image();
    portrait.src = syntheticFace || '/portrait.png';
    const crop = syntheticFace ? [0, 0, 480, 480] : [110, 0, 240, 240];
    await portrait.decode();
    const source = document.createElement('canvas');
    source.width = source.height = 480;
    const ctx = source.getContext('2d');
    window.fresh = [];
    window.Worker = class extends Worker {
      constructor(...args) {
        super(...args);
        this.addEventListener('error', event => console.error(event.message, event.filename, event.lineno));
        this.addEventListener('message', ({ data }) => {
          if (data.pose?.faceVisible) fresh.push({ received: performance.now(), captured: data.time });
        });
      }
    };
    window.requests = 0;
    window.angle = 0;
    setInterval(() => {
      ctx.fillRect(0, 0, 480, 480);
      if (window.blank) return;
      ctx.save();
      ctx.translate(240, 240);
      ctx.rotate(angle);
      ctx.drawImage(portrait, ...crop, -240, -240, 480, 480);
      ctx.restore();
    }, 1000 / 30);
    navigator.mediaDevices.getUserMedia = async constraints => {
      if (constraints.audio !== false) throw new Error('Unexpected audio request');
      if (++requests === 1) throw new DOMException('Denied', 'NotAllowedError');
      return window.stream = source.captureStream(30);
    };
    window.tracker = mount(document.querySelector('section'), document.querySelector('canvas'), message => {
      console.log(message);
      window.statusText = message;
    });
    window.pose = () => tracker.sample(performance.now());
  }, synthetic ? require('./test-vtuber-take.cjs').syntheticFace : null);
  assert.equal(await page.evaluate(() => requests), 0);
  const toggle = page.locator('button').first();
  await toggle.click();
  assert.equal(await page.evaluate(() => statusText), 'Camera access denied.');
  await toggle.click();
  await page.waitForFunction(() => pose().smile > 0.35);
  await page.waitForFunction(() => fresh.at(-1).received - fresh[0].received >= 4000);
  const frames = await page.evaluate(() => fresh.filter(f => f.received > fresh[0].received + 1000));
  const rate = (frames.length - 1) * 1000 / (frames.at(-1).received - frames[0].received);
  assert(frames.every((f, i) => !i || f.captured > frames[i - 1].captured));
  console.log('Fresh face results/sec after warmup:', rate.toFixed(1));
  await page.locator('button').last().click();
  assert.equal(await page.evaluate(() => statusText), 'Neutral face set.');
  await page.evaluate(() => { window.angle = Math.PI / 8; });
  await page.waitForFunction(() => pose().roll < -12);
  await page.evaluate(() => { window.blank = true; });
  await page.waitForFunction(() => statusText === 'Looking for a face.' && Math.abs(pose().roll) < 0.1);
  await page.evaluate(() => {
    const [track] = stream.getVideoTracks();
    track.stop();
    track.dispatchEvent(new Event('ended'));
  });
  assert.equal(await page.evaluate(() => statusText), 'Camera disconnected.');
  await page.evaluate(() => { window.blank = false; });
  await toggle.click();
  await page.waitForFunction(() => statusText === 'Tracking face.');
  await page.evaluate(() => tracker.destroy());
  assert.equal(await page.evaluate(() => stream.getVideoTracks()[0].readyState), 'ended');
  assert.deepEqual(await page.evaluate(() => pose()), neutral);
  assert.deepEqual(unexpected, []);
  assert.deepEqual(models, new Set(['/vendor/face_landmarker.task', '/vendor/pose_landmarker_lite.task']));
  console.log('PASS camera denial, both local models, smile, calibration, mirrored tilt, loss, restart and teardown');
} finally {
  await browser?.close();
  server.close();
}
