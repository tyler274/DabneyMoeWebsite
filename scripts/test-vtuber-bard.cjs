// Run bard-scene.py first. Serve public/ locally and point STUDIO_URL at /vtuber/studio/.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const root = process.argv[2] || 'target/bard-scene';
const url = process.env.STUDIO_URL || 'http://127.0.0.1:8178/vtuber/studio/';
const fixture = name => path.resolve(root, name);

async function checkShow(page, data) {
  const play = () => page.click('#play-book');
  const seek = seconds => page.locator('#narration').evaluate((a, t) => { a.currentTime = t; }, seconds);
  const waitScene = number => page.waitForFunction(n => document.querySelector('#scene').textContent === `Scene ${n} of 2`, number);
  const cues = data.cues.map((cue, i) => ({ ...cue, sceneId: i < 3 ? '__proto__' : 'opaque-2' }));
  await page.setInputFiles('#cues', { name: 'show.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({ ...data, cues })) });
  await seek(1);
  await waitScene(1);
  await page.selectOption('#set', 'night');
  await seek((cues[2].endMs + 150) / 1000);
  await waitScene(1);
  await seek(cues[3].startMs / 1000 + .1);
  await waitScene(2);
  assert.equal(await page.inputValue('#set'), 'plain');
  await page.selectOption('#set', 'hearth');
  await seek(1);
  await waitScene(1);
  assert.equal(await page.inputValue('#set'), 'night');
  await page.setInputFiles('#music', fixture('scene.wav'));
  await page.selectOption('#book-speed', '1');
  await play();
  await page.waitForFunction(() => document.querySelector('audio').currentTime > 1.3);
  await page.waitForFunction(() => window.fades.at(-1) === .045 && !window.ambience.paused);
  await seek(cues[2].endMs / 1000 + .05);
  await page.waitForFunction(() => window.fades.at(-1) === .2);
  await seek(1);
  await page.waitForFunction(() => window.fades.at(-1) === .045 && Math.abs(window.ambience.currentTime - document.querySelector('audio').currentTime) < .2);
  assert.ok(await page.isDisabled('#record-show'));
  assert.ok(await page.isDisabled('#clean'));
  await page.check('#rights');
  assert.ok(await page.isEnabled('#record-show'));
  assert.ok(await page.isDisabled('#stop-show'));
  await page.click('#clean');
  await page.waitForFunction(() => document.fullscreenElement?.id === 'show');
  await page.evaluate(() => document.exitFullscreen());
  await page.click('#record-show');
  await page.waitForFunction(() => !document.querySelector('#stop-show').disabled);
  await page.check('#voice-only');
  assert.ok(await page.evaluate(() => window.ambience.paused && window.fades.at(-1) === 0));
  const start = await page.locator('#narration').evaluate(a => a.currentTime);
  await page.waitForFunction(t => document.querySelector('audio').currentTime > t + 1.25, start);
  await play();
  await page.waitForFunction(() => document.querySelector('#review-show').readyState >= 1);
  assert.ok(await page.isDisabled('#stop-show'));
  const result = await page.evaluate(async () => {
    const video = document.querySelector('#review-show');
    const bytes = await fetch(video.src).then(r => r.arrayBuffer());
    const context = new AudioContext();
    const decoded = await context.decodeAudioData(bytes.slice(0));
    await context.close();
    video.muted = true;
    await video.play();
    await new Promise(resolve => video.requestVideoFrameCallback(resolve));
    const ctx = new OffscreenCanvas(1280, 720).getContext('2d');
    ctx.drawImage(video, 0, 0);
    video.pause();
    const center = ctx.getImageData(400, 0, 480, 720).data;
    return { width: video.videoWidth, height: video.videoHeight, size: bytes.byteLength, duration: decoded.duration,
      speech: decoded.getChannelData(0).some(v => v > .03), avatar: center.some((v, i) => i % 4 === 0 && v > 150),
      moon: ctx.getImageData(1100, 145, 1, 1).data[0] > 160 };
  });
  console.log('Clean clip', result);
  assert.equal(result.width, 1280);
  assert.equal(result.height, 720);
  assert.ok(result.speech && result.avatar && result.moon && result.duration > 1);
  await page.click('#discard-show');
  assert.ok(await page.isHidden('#clip'));
  await play();
  await page.click('#record-show');
  await page.waitForFunction(() => !document.querySelector('#stop-show').disabled);
  await seek(10);
  await page.waitForFunction(() => document.querySelector('#stop-show').disabled);
  await waitScene(2);
  assert.equal(await page.inputValue('#set'), 'hearth');
  await play();
}

async function run() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || 'chromium',
    chromiumSandbox: true, args: ['--enable-gpu', '--enable-unsafe-swiftshader'] });
  try {
    for (const unavailable of [false, true]) {
      const page = await browser.newPage({ reducedMotion: unavailable ? 'reduce' : 'no-preference' });
      const errors = [], requests = [];
      page.on('pageerror', e => errors.push(e.message));
      await page.route('**/*', route => {
        const r = route.request();
        if (r.method() !== 'GET' || !r.url().startsWith(new URL('.', url).href) || r.postData() || new URL(r.url()).search) {
          requests.push(r.url());
          return route.abort();
        }
        if (unavailable && r.url().endsWith('/renderer.js')) return route.abort();
        return route.continue();
      });
      await page.addInitScript(() => {
        window.devicesRequested = 0;
        window.fades = [];
        const schedule = AudioParam.prototype.setTargetAtTime;
        AudioParam.prototype.setTargetAtTime = function(...args) {
          window.fades.push(args[0]);
          return schedule.apply(this, args);
        };
        const connect = AudioContext.prototype.createMediaElementSource;
        AudioContext.prototype.createMediaElementSource = function(element) {
          if (element.id !== 'narration') window.ambience = element;
          return connect.call(this, element);
        };
        navigator.mediaDevices.getUserMedia = async () => {
          window.devicesRequested++;
          throw new DOMException('Denied', 'NotAllowedError');
        };
      });
      await page.goto(url);
      await page.selectOption('#mode', 'bard');
      assert.equal(await page.isChecked('#reduce-motion'), unavailable);
      await page.waitForFunction(failed => failed ? document.querySelector('#state').textContent.includes('unavailable')
        : document.querySelector('#state').textContent === 'Aha · 3D', unavailable);
      if (!unavailable) await page.evaluate(async () => {
        const { Studio } = await import('./renderer.js');
        const original = Studio.prototype.frame;
        window.frames = [];
        Studio.prototype.frame = function(now, face, speech, zoom) {
          const result = original.call(this, now, face, speech, zoom);
          if (result) window.frames.push({ time: document.querySelector('audio').currentTime, now, face, speech });
          return result;
        };
      });
      const audio = page.locator('#narration');
      const waitForAudio = async () => {
        await page.waitForFunction(() => !document.querySelector('#play-book').disabled ||
          document.querySelector('#bard-status').textContent.includes('Cannot play'));
        assert.equal(await page.isEnabled('#play-book'), true, await page.textContent('#bard-status'));
      };
      const suffix = unavailable ? 'wav' : 'm4b';
      const data = JSON.parse(fs.readFileSync(fixture(`${suffix}.performance.json`), 'utf8'));
      const start = performance.now();
      await page.setInputFiles('#book', fixture(`scene.${suffix}`));
      await waitForAudio();
      const ready = performance.now() - start;
      await page.setInputFiles('#cues', fixture(`${suffix}.performance.json`));
      await page.waitForFunction(() => !document.querySelector('#bard-status').textContent.startsWith('Checking'));
      assert.match(await page.textContent('#bard-status'), /Verified faithful/);
      await page.locator('#play-book').press('Space');
      await page.waitForFunction(() => document.querySelector('audio').currentTime > .65);
      await page.locator('#play-book').press('Space');
      const stopped = await audio.evaluate(a => a.currentTime);
      assert.ok(await audio.evaluate(a => a.paused));
      await page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))));
      assert.equal(await audio.evaluate(a => a.currentTime), stopped);
      await page.selectOption('#book-speed', '1.5');
      assert.equal(await audio.evaluate(a => a.playbackRate), 1.5);
      await page.locator('#book-position').press('Home');
      for (let i = 0; i < 4; ++i) await page.locator('#book-position').press('ArrowRight');
      assert.ok(Math.abs(await audio.evaluate(a => a.currentTime) - 4) < .01);
      if (!unavailable) {
        await page.waitForFunction(() => frames.at(-1)?.face.yaw < 0 && frames.at(-1)?.time === 4);
        assert.ok(await page.evaluate(() => window.frames.some(f => f.speech.open > .02)));
        await audio.evaluate(a => { a.currentTime = 6.1; });
        await page.waitForFunction(() => window.frames.at(-1)?.face.yaw > 0);
        await page.click('#play-book');
        await page.waitForFunction(() => window.frames.some(f => f.time > 6 && f.speech.open > .02 && f.face.yaw > 0));
        await audio.evaluate((a, end) => { a.currentTime = end / 1000 + .01; }, data.cues[2].endMs);
        await page.waitForFunction(([end, next]) => window.frames.some(f => f.time * 1000 >= end && f.time * 1000 < next &&
          f.face.yaw > 0 && !f.speech.active), [data.cues[2].endMs, data.cues[3].startMs]);
        await page.waitForFunction(() => window.frames.at(-1)?.face.smile > .5 && window.frames.at(-1)?.face.yaw < 0);
        await page.check('#reduce-motion');
        await page.waitForFunction(() => !window.frames.at(-1).face.yaw && !window.frames.at(-1).speech.active);
        await page.click('#play-book');
        const gaps = await page.evaluate(() => window.frames.slice(1).map((f, i) => f.now - window.frames[i].now));
        gaps.sort((a, b) => a - b);
        console.log('Submitted frames', gaps.length + 1, 'median/p95 interval ms', gaps[Math.floor(gaps.length / 2)], gaps[Math.floor(gaps.length * .95)]);
      }
      if (!unavailable) await checkShow(page, data);
      for (const invalid of [{ recordingSha256: '0'.repeat(64) }, { durationMs: data.durationMs + 500 }, { cues: [...data.cues].reverse() }]) {
        await page.setInputFiles('#cues', { name: 'bad.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({ ...data, ...invalid })) });
        await page.waitForFunction(() => document.querySelector('#bard-status').textContent.includes('without cues'));
        assert.ok(await page.isEnabled('#play-book'));
      }
      await page.click('#play-book');
      await page.waitForFunction(() => !document.querySelector('audio').paused);
      await page.selectOption('#mode', 'live');
      assert.ok(await audio.evaluate(a => a.paused));
      assert.equal(await page.evaluate(() => window.devicesRequested), 0);
      assert.deepEqual(requests, []);
      assert.deepEqual(errors, []);
      console.log(suffix, 'metadata ready ms', Math.round(ready), 'renderer unavailable', unavailable, 'unexpected requests', requests.length);
      await page.close();
    }
  } finally { await browser.close(); }
}
run().catch(error => { console.error(error); process.exitCode = 1; });
