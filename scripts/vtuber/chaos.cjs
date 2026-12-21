// Isolated origin only. Serve an allowlist from this checkout, never a live URL.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const base = path.resolve(__dirname, '../../public/vtuber/studio');
const seed = Number(process.env.VT_SEED ?? 513);
const cases = Number(process.env.VT_CASES ?? 256);
assert(Number.isInteger(seed) && Number.isInteger(cases) && cases > 0 && cases <= 100000);

async function run(browser, round) {
  const errors = [];
  const context = await browser.newContext({ serviceWorkers: 'block' });
  await context.routeWebSocket('**/*', socket => { errors.push('unexpected socket'); socket.close(); });
  await context.route('**/*', route => {
    const req = route.request(), url = new URL(req.url());
    if (url.origin === 'http://localhost' && req.method() === 'GET' && !url.search) {
      const name = url.pathname.slice(1) || 'index.html';
      // Keep the Leptos workspace, tracking and audio controls real. Only the
      // GPU renderer and optional model library are synthetic.
      if (name === 'workspace-wasm.js') return route.fulfill({path: path.join(base, 'renderer.js')});
      if (name === 'avatars.js') return route.fulfill({contentType: 'text/javascript', body: 'export function mountAvatars() {}'});
      if (name === 'renderer.js') return route.fulfill({ contentType: 'text/javascript', body: `
        export { default } from './workspace-wasm.js';
        export * from './workspace-wasm.js';
        export class Studio {
          static create() { return new Studio(); }
          load_aha() {} load_live() {} frame() { return true; }
          select(live) { window.switches.push(live); }
          free() { window.freed++; }
        }` });
      if (name === 'aha/aha.glb') return route.fulfill({body: 'synthetic'});
      if (['index.html', 'studio.css', 'studio.js', 'renderer_bg.wasm', 'tracking/tracking.js', 'tracking/pose.js',
          'media/media.js', 'media/capture.js', 'media/flac-worker.js', 'media/libflac.min.wasm.js',
          'media/libflac.min.wasm.wasm', 'media/bard.js', 'media/performance.js', 'media/stage.js',
          'media/follow.js', 'media/show-capture.js'].includes(name)) {
        return route.fulfill({ path: path.join(base, name) });
      }
    }
    errors.push(`${req.method()} ${req.url()}`);
    return route.abort();
  });
  const page = await context.newPage();
  page.on('pageerror', error => errors.push(error.message));
  await page.addInitScript(() => {
    const workers = [], tracks = [], calls = [], contexts = [];
    Object.assign(window, {workers, tracks, calls, contexts, switches: [], freed: 0, denial: true});
    window.Worker = class {
      constructor(url) { this.url = String(url); workers.push(this); }
      postMessage() { if (this.dead) throw Error('posted to dead worker'); }
      terminate() { this.dead = true; }
    };
    const Native = window.AudioContext;
    window.AudioContext = class extends Native { constructor() { super(); contexts.push(this); } };
    const synth = new Native();
    window.synth = synth;
    const id = 'converted', label = 'nihilux_513';
    navigator.mediaDevices.enumerateDevices = async () => [{kind:'audioinput', deviceId:id, label}];
    navigator.mediaDevices.getUserMedia = async ({audio, video}) => {
      calls.push(video ? 'camera' : audio?.deviceId?.exact);
      if (denial) throw new DOMException('Denied', 'NotAllowedError');
      const stream = video ? document.createElement('canvas').captureStream(1) : synth.createMediaStreamDestination().stream;
      const [track] = stream.getTracks(); tracks.push(track);
      if (!video) {
        Object.defineProperty(track, 'label', {value: label});
        track.getSettings = () => ({deviceId:id});
      }
      if (window.defer) await new Promise(resolve => { window.release = resolve; });
      return stream;
    };
    // Inspect actual pagehide cleanup synchronously, before the realm disappears.
    window.addEventListener('load', () => window.addEventListener('pagehide', () => {
      sessionStorage.cleanup = JSON.stringify({freed, stopped: tracks.every(t => t.readyState === 'ended'),
        terminated: workers.every(w => w.dead), closed: contexts.every(c => c.state === 'closed')});
      synth.close();
    }));
  });
  try {
    await page.goto('http://localhost/');
    await page.waitForSelector('#list-mics');
    await page.waitForSelector('#tracking button');
    assert.deepEqual(await page.evaluate(() => calls), []);
    const click = id => page.locator('#' + id).first().click({ timeout: 5000 });
    const wait = fn => page.waitForFunction(fn, null, {timeout: 6000});
    await click('tracking button');
    await wait(() => document.querySelector('#tracking-status').textContent.includes('denied'));
    await click('list-mics');
    await page.selectOption('#converted-mic', 'converted');
    await click('connect-mic');
    await wait(() => document.querySelector('#media-status').textContent.includes('Cannot connect'));
    await page.evaluate(() => { window.denial = false; window.defer = true; });
    await click('tracking button');
    await click('tracking button');
    await page.evaluate(() => { window.defer = false; release(); });
    await wait(() => tracks[0].readyState === 'ended');
    await click('connect-mic');
    await click('record-take');
    await page.evaluate(() => workers[0].onerror({ message: 'Injected codec failure' }));
    await click('record-take');
    await page.evaluate(async () => {
      await workers[0].onmessage({ data: {ready: true} });
      workers[0].onerror({message:'late error'});
      if (!workers[0].dead || workers[1].dead || !document.querySelector('#finish-take').disabled) throw Error('stale callback');
      const mic = tracks.at(-1);
      mic.stop(); mic.dispatchEvent(new Event('ended'));
      if (!workers[1].dead) throw Error('device loss leaked codec');
    });
    await click('connect-mic');
    await click('record-take');
    await page.setInputFiles('#archive', { name:'synthetic.zip', mimeType:'application/zip', buffer:Buffer.from('fixture') });
    await wait(() => !document.querySelector('#live').disabled);
    await page.evaluate(n => {
      for (let i=0; i<n; i++) document.getElementById(i % 2 ? 'live' : 'aha').click();
      if (switches.slice(-n).some((v,i) => v !== Boolean(i%2)) || switches.length < n) throw Error('lost switch');
      if (!document.querySelector('#take').hidden || document.querySelector('#monitor-mic').checked) throw Error('unintended capture');
    }, 32 + round);
    assert.deepEqual(await page.evaluate(() => calls), ['camera','converted','camera','converted','converted']);
    await page.reload();
    assert.deepEqual(await page.evaluate(() => JSON.parse(sessionStorage.cleanup)),
      {freed:1, stopped:true, terminated:true, closed:true});
    assert.deepEqual(await page.evaluate(() => calls), []);
    assert.deepEqual(errors, []);
  } finally { await context.close(); }
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM, chromiumSandbox: true,
    args: ['--autoplay-policy=no-user-gesture-required'] });
  try {
    const rounds = Math.ceil(cases / 256);
    for (let i = 0; i < rounds; i++) await run(browser, (seed + i) % 32);
    console.log(`${rounds} isolated chaos rounds passed`);
  } finally { await browser.close(); }
})().catch(error => {
  fs.mkdirSync('target/failures', {recursive:true});
  fs.writeFileSync('target/failures/chaos.txt', `VT_SEED=${seed} VT_CASES=${cases}\n${error.stack}`);
  console.error(error); process.exitCode = 1;
});
