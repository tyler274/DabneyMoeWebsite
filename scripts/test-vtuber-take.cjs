// Local test only. Set PORTRAIT to a public-domain face image and CHROMIUM to the browser.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const url = process.env.STUDIO_URL || 'http://127.0.0.1:8178/vtuber/studio/';
const origin = new URL(url).origin;
assert.ok(['127.0.0.1', 'localhost'].includes(new URL(url).hostname));
const portrait = readFileSync(process.env.PORTRAIT).toString('base64');

async function verify() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM, chromiumSandbox: true,
    headless: !process.env.HEADED, args: ['--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required', '--enable-gpu'] });
  const errors = [];
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 1050 } });
    page.on('pageerror', error => { errors.push(error.message); console.error(error); });
    await page.route('**/*', route => {
      const r = route.request();
      if (r.url().startsWith(origin + '/') && r.method() === 'GET') return route.continue();
      errors.push(r.url()); return route.abort();
    });
    await page.addInitScript(() => {
      window.calls = 0; window.fresh = []; window.workers = new Set();
      navigator.mediaDevices.getUserMedia = async () => { calls++; throw Error('Unexpected device request'); };
      window.Worker = class extends Worker {
        constructor(...args) {
          super(...args); workers.add(this);
          this.addEventListener('message', ({data}) => { if (data.pose) fresh.push([performance.now(), data.time]); });
        }
        terminate() { workers.delete(this); super.terminate(); }
      };
    });
    await page.goto(url);
    await page.waitForFunction(() => document.querySelector('#state').textContent === 'Aha · 3D');
    assert.equal(await page.evaluate(() => calls), 0);
    console.log('Graphics', await page.evaluate(async data => {
      const img = new Image(); img.src = 'data:image/jpeg;base64,' + data; await img.decode();
      const source = document.createElement('canvas'); source.width = source.height = 480;
      const ctx = source.getContext('2d');
      window.paint = setInterval(() => {
        ctx.save(); ctx.translate(240,240); ctx.rotate(0.15 * Math.sin(performance.now()/500));
        ctx.drawImage(img, -240, -240, 480, 480 * img.height / img.width); ctx.restore();
      }, 1000 / 30);
      const deviceId = 'virtual', label = 'nihilux_123';
      navigator.mediaDevices.enumerateDevices = async () => [{ kind: 'audioinput', deviceId, label }];
      navigator.mediaDevices.getUserMedia = async ({ audio, video }) => {
        calls++;
        if (video && audio === false) {
          const stream = source.captureStream(30); window.camera = stream.getVideoTracks()[0]; return stream;
        }
        if (audio?.deviceId?.exact !== deviceId || video) throw Error('Unexpected media constraints');
        const synth = window.synth = new AudioContext();
        const tone = synth.createOscillator(), gain = synth.createGain(), dest = synth.createMediaStreamDestination();
        tone.connect(gain).connect(dest); tone.start();
        for (let i=0;i<30;i++) {
          gain.gain.setValueAtTime(0.25, synth.currentTime + i);
          gain.gain.setValueAtTime(0, synth.currentTime + i + 0.55);
        }
        const mic = window.mic = dest.stream.getAudioTracks()[0];
        Object.defineProperty(mic, 'label', { value: label }); mic.getSettings = () => ({ deviceId });
        return dest.stream;
      };
      const gl = document.createElement('canvas').getContext('webgl2');
      const debug = gl?.getExtension('WEBGL_debug_renderer_info');
      return debug && gl.getParameter(debug.UNMASKED_RENDERER_WEBGL);
    }, portrait));
    await page.click('#tracking button:first-child');
    await page.waitForFunction(() => fresh.length > 10);
    await page.click('#list-mics'); await page.selectOption('#converted-mic', 'virtual'); await page.click('#connect-mic');
    await page.click('#record-take');
    await page.waitForFunction(() => !document.querySelector('#finish-take').disabled);
    const rates = await page.evaluate(async () => {
      const results = [];
      const next = () => new Promise(resolve => new MutationObserver((_, observer) => {
        observer.disconnect(); resolve(performance.now());
      }).observe(document.querySelector('#rate'), { childList: true }));
      let start = await next();
      for (let i=0;i<5;i++) {
        const end = await next();
        const frames = fresh.filter(([t]) => t > start && t <= end);
        if (frames.some(([,t],j) => j && t <= frames[j-1][1])) throw Error('Repeated camera frame');
        results.push([Number(document.querySelector('#rate').textContent.match(/(\d+) fps/)[1]), frames.length*1000/(end-start)]);
        start=end;
      }
      return results;
    });
    console.log('Recording [render submissions/s, fresh face results/s]', rates);
    await page.screenshot({ path:'/tmp/aha-integrated-recording.png', fullPage:true });
    await page.click('#finish-take');
    await page.waitForFunction(() => document.querySelector('#take video').readyState >= 1 && mic.readyState === 'ended');
    console.log('Decoded take', await page.evaluate(async () => {
      const video = document.querySelector('#take video');
      if (video.videoWidth !== 1280 || video.videoHeight !== 720) throw Error('Wrong dimensions');
      const durations=[];
      for (const link of document.querySelectorAll('#take a')) {
        const bytes = await fetch(link.href).then(r => r.arrayBuffer());
        if (link.download.endsWith('.flac') && String.fromCharCode(...new Uint8Array(bytes,0,4)) !== 'fLaC') throw Error('Invalid FLAC');
        const audio = await synth.decodeAudioData(bytes);
        if (!audio.getChannelData(0).some(x=>x>0.05)) throw Error('Missing speech');
        durations.push(audio.duration);
      }
      await video.play();
      await new Promise(resolve => video.requestVideoFrameCallback(resolve));
      const ctx = new OffscreenCanvas(1280,720).getContext('2d'); ctx.drawImage(video,0,0);
      const data = ctx.getImageData(0,0,1280,720).data;
      if (!data.some((v,i) => i%4 === 0 && v > 150)) throw Error('Blank avatar video');
      video.pause(); return durations;
    }));
    await page.click('#replay-take');
    await page.waitForFunction(() => document.querySelector('#media-status').textContent === 'Replaying converted voice.');
    await page.screenshot({path:'/tmp/aha-integrated-replay.png',fullPage:true});
    await page.waitForFunction(() => document.querySelector('#stop-replay').disabled);
    await page.evaluate(() => { clearInterval(paint); dispatchEvent(new PageTransitionEvent('pagehide')); });
    await page.waitForFunction(() => camera.readyState === 'ended' && workers.size === 0);
    assert.deepEqual(errors, []);
    console.log('PASS recording, video and FLAC playback, local-only requests, teardown');
    assert.ok(rates.every(([fps,fresh]) => fps>=30 && fresh>=15), 'Concurrent performance floor missed');
  } finally { await browser.close(); }
}
verify().catch(error => { console.error(error); process.exitCode = 1; });
