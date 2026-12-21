// Isolated synthetic renderer, files and devices. No real mic, camera or desktop calls.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const path = require('node:path');
const { createHash } = require('node:crypto');
const base = path.resolve(__dirname, '../public/vtuber/studio');
const origin = 'http://localhost';
const files = ['index.html', 'studio.css', 'studio.js', 'renderer_bg.wasm',
  'tracking/pose.js', 'tracking/tracking.js', 'media/media.js', 'media/capture.js', 'media/flac-worker.js',
  'media/libflac.min.wasm.js', 'media/libflac.min.wasm.wasm'];
const renderer = `
  export { default } from './workspace-wasm.js';
  export * from './workspace-wasm.js';
  export class Studio {
    static create(canvas) {
      if (canvas.isConnected) throw Error('Renderer connected to the UI');
      const studio = new Studio(); studio.ctx = canvas.getContext('2d'); return studio;
    }
    set_transparent(value) { window.transparent = value; }
    load_aha() { this.ready = true; }
    load_live(bytes) { if (bytes[0] !== 80) throw Error('Bad model'); }
    load_3d(id, bytes, vrm) { window.loaded3D = {id, size:bytes.length, vrm}; }
    select(live) { window.liveSelected = live; }
    frame(now, pose, speech, zoom) {
      if (!this.ready) return false;
      if (window.fail) throw Error('Render fault');
      window.preview = {pose, speech, zoom};
      this.ctx.clearRect(0,0,1280,720);
      this.ctx.fillStyle = liveSelected ? '#ffff00' : '#0000ff';
      this.ctx.fillRect(600,320,80,80);
      return true;
    }
    free() { window.freed = (window.freed || 0) + 1; }
  }`;
const library = `
  export function mountAvatars(root) {
    const control = document.createElement('button'); control.textContent = 'Synthetic GLB';
    let state = null;
    control.onclick = () => {
      state = { physics: 'balanced', mappings: {Smile: 'mouthSmile'} };
      document.dispatchEvent(new CustomEvent('studio-avatar-change', {detail:{id:'model1',kind:'glb'}}));
    };
    const picker = document.createElement('input'); picker.type = 'file'; picker.id = 'avatar-file';
    picker.onchange = async () => {
      const file = picker.files[0]; picker.value = '';
      const hash = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
      const id = 'avatar-' + Array.from(new Uint8Array(hash), n => n.toString(16).padStart(2,'0')).join('');
      state = { id, profiles: { [id]: {physics: true, speed: 1.5} } };
      document.dispatchEvent(new CustomEvent('studio-avatar-change', {detail:{id,kind:'vrm'}}));
    };
    document.addEventListener('studio-avatar-change', ({detail}) => { if (state?.id && state.id !== detail.id) state = null; });
    root.append(control,picker);
    return {getState: () => state, restore(value) {
      state = value; window.restored = value;
      if (value.id) document.dispatchEvent(new CustomEvent('studio-avatar-change', {detail:{id:value.id,kind:'vrm'}}));
    }, destroy() { window.libraryClosed = true; }};
  }`;
const desktop = `
  export async function mountDesktop(root, api) {
    window.output = api;
    root.textContent = 'Synthetic output';
    return {destroy() { window.desktopClosed = true; }};
  }`;

async function main() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || 'chromium', chromiumSandbox: true,
    args: ['--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'] });
  const errors = [];
  try {
    const page = await browser.newPage({ serviceWorkers: 'block', viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(10000);
    page.on('pageerror', error => { errors.push(error.message); console.error(error); });
    let extensions = true;
    await page.route('**/*', route => {
      const request = route.request(), url = new URL(request.url());
      if (request.method() === 'GET' && url.origin === origin && !url.search) {
        const name = url.pathname.slice(1) || 'index.html';
        if (name === 'aha/aha.glb') return route.fulfill({body: 'synthetic'});
        if (name === 'workspace-wasm.js') return route.fulfill({path: path.join(base, 'renderer.js')});
        if (files.includes(name)) return route.fulfill({path: path.join(base, name)});
        const body = { 'renderer.js': renderer, 'avatars.js': library, 'desktop.js': desktop }[name];
        if (body && (name === 'renderer.js' || extensions)) return route.fulfill({contentType: 'text/javascript', body});
        if (body) return route.fulfill({ status: 404 });
      }
      errors.push(request.url());
      return route.abort();
    });
    await page.addInitScript(() => {
      if (sessionStorage.corrupt) {
        localStorage.setItem('aha.studio.project.v1', '{');
        delete sessionStorage.corrupt;
      }
      window.calls = [];
      window.__TAURI_INTERNALS__ = {};
      navigator.mediaDevices.getUserMedia = async () => { calls.push('unexpected'); throw Error('No devices allowed'); };
      window.switched = [];
      document.addEventListener('studio-avatar-change', ({detail}) => switched.push(detail.id));
      window.pixel = (x, y) => Array.from(document.querySelector('#program').getContext('2d').getImageData(x,y,1,1).data);
      window.waitFrames = async () => {
        await new Promise(requestAnimationFrame);
        await new Promise(requestAnimationFrame);
      };
    });
    await page.goto(origin);
    const ready = () => page.waitForFunction(() => window.output && document.querySelector('#avatar-tools button') && document.querySelector('#list-mics'));
    const project = () => page.evaluate(() => output.getProject());
    const pixel = (x, y) => page.evaluate(async ([x, y]) => { await waitFrames(); return window.pixel(x, y); }, [x, y]);
    const click = id => page.click('#' + id);
    await ready();
    assert.equal(await page.evaluate(() => transparent && !calls.length && !output.getAudioStream() &&
      output.canvas === document.querySelector('canvas') && document.querySelectorAll('canvas').length === 1), true);
    assert.deepEqual(await pixel(640, 360), [0, 0, 255, 255]);
    for (const width of [1440, 1130, 1024, 768, 640, 390, 320]) {
      await page.setViewportSize({width, height: 900});
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, `Overflow: ${width}`);
    }
    await page.setViewportSize({width: 1440, height: 960});
    await page.selectOption('#background', 'transparent');
    assert.deepEqual(await pixel(0, 0), [0, 0, 0, 0]);
    await page.selectOption('#background', 'chroma');
    assert.deepEqual(await pixel(0, 0), [0, 255, 0, 255]);
    await page.fill('#pan', '25');
    assert.deepEqual(await pixel(960, 360), [0, 0, 255, 255]);
    await click('undo');
    assert.deepEqual(await pixel(640, 360), [0, 0, 255, 255]);
    await page.keyboard.press('e');
    await page.waitForFunction(() => preview.pose.blinkR === 1 && !preview.pose.blinkL);
    await page.keyboard.press('Escape');
    await page.selectOption('#pose', 'armL');
    await page.waitForFunction(() => preview.pose.armL?.upper[2] === 75 && preview.pose.bodyVisible === 1);
    await page.selectOption('#pose', '');
    await click('avatar-tools button');
    const model = (await project()).avatar;
    assert.equal(model.state.physics, 'balanced');
    await click('scenes button:nth-child(2)');
    assert.deepEqual((await project()).avatar, model);
    await page.waitForFunction(() => preview.zoom === 1.65);
    await page.waitForFunction(() => pixel(0, 0).join() === '48,52,81,255');
    await page.keyboard.press('1');
    await page.waitForFunction(() => pixel(0, 0).join() === '0,255,0,255');
    const vrm = { name: 'private-model.vrm', mimeType: 'application/octet-stream', buffer: Buffer.from('synthetic VRM') };
    await page.setInputFiles('#avatar-file', vrm);
    await page.waitForFunction(() => output.getProject().avatar.asset?.endsWith('.vrm'));
    const vrmProject = await project();
    await page.reload();
    await ready();
    await page.waitForFunction(() => window.loaded3D?.vrm && window.restored?.profiles[loaded3D.id]?.speed === 1.5);
    assert.deepEqual(await project(), vrmProject);
    await click('aha');
    const modelFile = { name: 'private-model.zip', mimeType: 'application/zip', buffer: Buffer.from('PK fixture') };
    await page.setInputFiles('#archive', modelFile);
    await page.waitForFunction(() => liveSelected && document.querySelector('#asset-count').value === '1 linked');
    assert.deepEqual(await pixel(640, 360), [255, 255, 0, 255]);
    assert.deepEqual(await page.evaluate(() => switched.slice(-3)), [vrmProject.avatar.id, 'aha', 'live']);
    const png = await page.evaluate(() => {
      const c = document.createElement('canvas'); c.width = c.height = 12;
      const context = c.getContext('2d'); context.fillStyle = 'red'; context.fillRect(0,0,12,12);
      return c.toDataURL().split(',')[1];
    });
    const file = { name: 'private-image.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') };
    await page.setInputFiles('#add-prop', file);
    await page.waitForFunction(() => pixel(640, 360).join() === '255,0,0,255');
    await click('behind');
    assert.deepEqual(await pixel(640, 360), [255, 255, 0, 255]);
    await click('visible');
    assert.deepEqual(await pixel(570, 360), [0, 255, 0, 255]);
    await click('undo');
    assert.deepEqual(await pixel(570, 360), [255, 0, 0, 255]);
    const saved = await project();
    assert.equal(saved.scenes[0].props[0].asset, `assets/${createHash('sha256').update(file.buffer).digest('hex')}.png`);
    assert.doesNotMatch(JSON.stringify(saved), /private-|deviceId|blob:|data:|http:/);
    await page.reload();
    await ready();
    await page.waitForFunction(() => liveSelected && pixel(570,360)[0] === 255);
    assert.deepEqual(await project(), saved);
    for (const field of ['path', 'bounds', 'device', 'version', 'layer', 'depth']) {
      assert.equal(await page.evaluate(async field => {
        const bad = output.getProject();
        if (field === 'path') bad.scenes[0].image = '../private.png';
        if (field === 'bounds') bad.scenes[0].zoom = 99;
        if (field === 'device') bad.avatar.state = { settings: { deviceId: 'raw' } };
        if (field === 'version') bad.version = 99;
        if (field === 'layer') bad.scenes[0].props[0].asset = 'https://example.org/p.png';
        if (field === 'depth') bad.avatar.state = JSON.parse('['.repeat(20) + '0' + ']'.repeat(20));
        try { await output.loadProject(bad); } catch { return true; }
        return false;
      }, field), true, field);
      assert.deepEqual(await project(), saved);
    }
    await page.evaluate(async () => {
      const modified = output.getProject();
      modified.scenes[0].image = `assets/${'0'.repeat(64)}.png`;
      await output.loadProject(modified);
    });
    await page.waitForFunction(() => document.querySelector('#asset-count').value === '1 missing');
    await page.setInputFiles('#relink', { ...file, buffer: Buffer.from('wrong bytes') });
    await page.waitForFunction(() => document.querySelector('#project-status').textContent.includes('does not match'));
    await page.evaluate(() => { sessionStorage.corrupt = '1'; });
    await page.reload();
    await ready();
    await page.waitForFunction(() => liveSelected);
    assert.deepEqual(await project(), saved);
    await page.evaluate(() => {
      const synth = window.synth = new AudioContext();
      const dest = synth.createMediaStreamDestination();
      const source = synth.createOscillator(); source.connect(dest); source.start();
      const [track] = dest.stream.getAudioTracks();
      const deviceId = 'virtual', label = 'nihilux_901';
      Object.defineProperty(track, 'label', {value: label});
      track.getSettings = () => ({deviceId});
      window.track = track;
      navigator.mediaDevices.enumerateDevices = async () => [{kind:'audioinput', deviceId, label}];
      navigator.mediaDevices.getUserMedia = async ({audio, video}) => {
        if (video || audio.deviceId.exact !== deviceId) throw Error('Unexpected device');
        calls.push(deviceId);
        return dest.stream;
      };
      const Recorder = window.MediaRecorder;
      window.MediaRecorder = class extends Recorder {
        constructor(stream, options) {
          if (stream.getTracks().length !== 2 || stream.getVideoTracks()[0].canvas !== output.canvas) throw Error('Unexpected recorded source');
          super(stream, options);
        }
      };
    });
    await click('list-mics');
    await page.selectOption('#converted-mic', 'virtual');
    await click('connect-mic');
    await page.waitForFunction(() => output.getAudioStream()?.getAudioTracks()[0] === track);
    await click('record-take');
    await page.waitForFunction(() => !document.querySelector('#finish-take').disabled);
    await page.waitForTimeout(500);
    await click('scenes button:nth-child(2)');
    await page.waitForFunction(() => pixel(0, 0).join() === '48,52,81,255');
    await page.waitForTimeout(500);
    await click('finish-take');
    await page.waitForFunction(() => document.querySelector('#take video').readyState >= 1 && track.readyState === 'ended');
    const clips = await page.evaluate(async () => {
      const video = document.querySelector('#take video');
      const ctx = new OffscreenCanvas(1280,720).getContext('2d');
      const colors = new Set();
      await video.play();
      while (!video.ended) {
        ctx.drawImage(video, 0, 0);
        const [r, g, b] = ctx.getImageData(10, 10, 1, 1).data;
        if (g > 200 && r < 20) colors.add('green');
        if (g < 90 && b > 50) colors.add('solid');
        await new Promise(requestAnimationFrame);
      }
      await synth.close();
      return [...colors];
    });
    assert.deepEqual(clips, ['green', 'solid']);
    await page.evaluate(() => { window.fail = true; });
    await page.waitForFunction(() => window.freed === 1 && window.desktopClosed && window.libraryClosed);
    assert.equal(await page.locator('#tracking button, #list-mics').count(), 0);
    assert.deepEqual(await page.evaluate(() => calls), ['virtual']);
    extensions = false;
    await page.reload();
    await page.waitForFunction(() => document.querySelector('#list-mics') && window.preview);
    assert.equal(await page.evaluate(() => !calls.length && document.querySelector('#desktop-tools').hidden), true);
    assert.deepEqual(errors, []);
    console.log('PASS synthetic workspace: clean program, scene transitions in decoded take, assets, recovery, consent boundaries, teardown and extension fallback');
  } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
