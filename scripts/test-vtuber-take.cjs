// Local test only. Use --synthetic or set PORTRAIT to a public-domain face image.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const { readFileSync, mkdtempSync } = require('node:fs');
const { join } = require('node:path');
const { tmpdir } = require('node:os');
// A drawn test card for exercising the real MediaPipe graphs offline. No
// inference mocks or prerecorded landmark results enter the capture stream.
exports.syntheticFace = `data:image/svg+xml;base64,${Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="480" height="480">
  <defs>
    <radialGradient id="skin"><stop stop-color="#ffecd4"/><stop offset=".7" stop-color="#eeb892"/><stop offset="1" stop-color="#b26f55"/></radialGradient>
    <g id="eye">
      <path d="M-57 -27 Q-10 -58 40 -26" stroke="#432921" stroke-width="14" fill="none"/>
      <path d="M-45 0 Q-4 -34 39 0 Q0 25 -45 0" fill="white" stroke="#351819" stroke-width="3"/>
      <circle r="15" fill="#663c2d"/><circle r="10" fill="#171215"/><circle cx="3" cy="-6" r="4" fill="white"/>
    </g>
  </defs>
  <rect width="480" height="480" fill="#c9dfef"/><ellipse cx="240" cy="208" rx="178" ry="199" fill="#3c211a"/>
  <path d="M70 192 Q90 42 232 63 Q401 57 410 190 Q393 340 318 406 Q240 469 163 406 Q83 342 70 192" fill="url(#skin)"/>
  <use href="#eye" x="172" y="210"/><use href="#eye" x="308" y="210"/>
  <path d="M240 210 L209 288 Q239 310 271 288" fill="#c27a63"/>
  <path d="M159 324 Q240 354 321 324 Q240 430 159 324" fill="#c25858"/>
  <path d="M170 330 Q240 354 310 330 Q240 390 170 330" fill="#fff"/>
</svg>`).toString('base64')}`;

async function verify() {
  const url = process.env.STUDIO_URL || 'http://127.0.0.1:8178/vtuber/studio/';
  const origin = new URL(url).origin;
  assert.ok(['127.0.0.1', 'localhost'].includes(new URL(url).hostname));
  const portrait = process.argv.includes('--synthetic') ? exports.syntheticFace :
    'data:image/jpeg;base64,' + readFileSync(process.env.PORTRAIT).toString('base64');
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
      window.MediaRecorder = class extends MediaRecorder {
        constructor(stream, options) {
          if (stream.getTracks().length !== 2 || stream.getAudioTracks().length !== 1 ||
              document.querySelectorAll('canvas').length !== 1 || stream.getVideoTracks()[0]?.canvas !== document.querySelector('#program')) {
            throw Error('Unexpected source in the studio recording');
          }
          super(stream, options);
        }
      };
      navigator.mediaDevices.getUserMedia = async () => { calls++; throw Error('Unexpected device request'); };
      window.Worker = class extends Worker {
        constructor(...args) {
          super(...args); workers.add(this);
          this.addEventListener('message', ({data}) => { if (data.pose?.faceVisible) fresh.push([performance.now(), data.time]); });
        }
        terminate() { workers.delete(this); super.terminate(); }
      };
    });
    await page.goto(url);
    await page.waitForFunction(() => document.querySelector('#state')?.textContent === 'Aha · 3D');
    assert.equal(await page.evaluate(() => calls), 0);
    console.log('Graphics', await page.evaluate(async data => {
      const img = new Image(); img.src = data; await img.decode();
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
    const screenshots = mkdtempSync(join(tmpdir(), 'aha-integrated-'));
    console.log('Take screenshots', screenshots);
    await page.screenshot({ path:join(screenshots, 'recording.png'), fullPage:true });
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
    await page.screenshot({path:join(screenshots, 'replay.png'),fullPage:true});
    await page.waitForFunction(() => document.querySelector('#stop-replay').disabled);
    await page.evaluate(() => { clearInterval(paint); dispatchEvent(new PageTransitionEvent('pagehide')); });
    await page.waitForFunction(() => camera.readyState === 'ended' && workers.size === 0);
    assert.deepEqual(errors, []);
    console.log('PASS recording, video and FLAC playback, local-only requests, teardown');
    assert.ok(rates.every(([fps,fresh]) => fps>=30 && fresh>=15), 'Concurrent performance floor missed');
  } finally { await browser.close(); }
}
if (require.main === module) verify().catch(error => { console.error(error); process.exitCode = 1; });
