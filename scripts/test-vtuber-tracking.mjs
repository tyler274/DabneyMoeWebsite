// Node 22+, playwright-core and CHROMIUM pointing to a Chromium executable.
// The NASA portrait of Eileen Collins is public domain. Only the test server
// downloads it, before Chromium starts. No microphone or physical camera.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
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
console.log('PASS delayed wink, head turn, stale decay, calibration and mirroring');
if (process.argv.includes('--unit')) process.exit(0);

const { chromium } = createRequire(import.meta.url)('playwright-core');
const portrait = process.env.PORTRAIT ? await readFile(process.env.PORTRAIT) : execFileSync('curl', ['-fsSL', 'https://raw.githubusercontent.com/scikit-image/scikit-image/v0.24.0/skimage/data/astronaut.png']);
assert.equal(createHash('sha256').update(portrait).digest('hex'), '88431cd9653ccd539741b555fb0a46b61558b301d4110412b5bc28b5e3ea6cb5');
const directory = new URL('../public/vtuber/studio/tracking/', import.meta.url);
const server = createServer(async (req, res) => {
  if (req.url === '/') return res.end('<!doctype html><section></section><canvas></canvas>');
  if (req.url === '/portrait.png') return res.end(portrait);
  if (/^\/(vendor\/)?[\w.-]+\.(m?js|wasm|task)$/.test(req.url)) {
    const mime = req.url.endsWith('wasm') ? 'application/wasm' : req.url.endsWith('js') ? 'text/javascript' : 'application/octet-stream';
    res.setHeader('Content-Type', mime);
    return res.end(await readFile(new URL(req.url.slice(1), directory)));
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
  await page.context().route('**/*', route => {
    const request = route.request();
    if (request.url().startsWith(origin + '/') && request.method() === 'GET') return route.continue();
    unexpected.push(request.url());
    return route.abort();
  });
  page.on('pageerror', error => unexpected.push(error.message));
  page.on('console', msg => console.log(msg.text()));
  await page.goto(origin);
  await page.evaluate(async () => {
    const { mount } = await import('./tracking.js');
    const portrait = new Image();
    portrait.src = '/portrait.png';
    await portrait.decode();
    const source = document.createElement('canvas');
    source.width = source.height = 480;
    const ctx = source.getContext('2d');
    window.fresh = [];
    window.Worker = class extends Worker {
      constructor(...args) {
        super(...args);
        this.addEventListener('message', ({ data }) => {
          if (data.pose) fresh.push({ received: performance.now(), captured: data.time });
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
      ctx.drawImage(portrait, 110, 0, 240, 240, -240, -240, 480, 480);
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
  });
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
  console.log('PASS camera denial, real inference, smile, calibration, mirrored tilt, face loss, teardown and local requests');
} finally {
  await browser?.close();
  server.close();
}
