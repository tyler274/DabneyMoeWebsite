// Exercise the production WASM, not a JS implementation of garment motion.
// No camera or microphone access. VT_RENDERER_DIR may select a private rebuild.
const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const { chromium } = require('playwright-core');
const { createHash } = require('node:crypto');

(async () => {
  const studio = path.resolve(__dirname, '../public/vtuber/studio');
  const renderer = process.env.VT_RENDERER_DIR || studio;
  const synthetic = process.argv.includes('--synthetic') ? require('./test-vtuber-take.cjs').syntheticFace : null;
  const portrait = synthetic ? null : process.env.PORTRAIT ? fs.readFileSync(process.env.PORTRAIT) :
    process.argv.includes('--record') && require('node:child_process').execFileSync('curl', [
      '-fsSL', 'https://raw.githubusercontent.com/scikit-image/scikit-image/v0.24.0/skimage/data/astronaut.png']);
  if (portrait) assert.equal(createHash('sha256').update(portrait).digest('hex'),
    '88431cd9653ccd539741b555fb0a46b61558b301d4110412b5bc28b5e3ea6cb5', 'Use the tracking test astronaut fixture');
  const browser = await chromium.launch({executablePath: process.env.CHROMIUM,
    chromiumSandbox: true, args: ['--enable-gpu', '--use-fake-device-for-media-stream']});
  try {
    const page = await browser.newPage({viewport: {width: 1280, height: 720}});
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.route('**/*', route => {
      const file = new URL(route.request().url()).pathname.slice(1);
      if (!file) return route.fulfill({contentType: 'text/html', body: '<canvas width="1280" height="720"></canvas>'});
      if (file === 'portrait.png' && portrait) return route.fulfill({contentType: 'image/png', body: portrait});
      if (file === 'aha/aha.glb' || /^tracking\/(vendor\/)?[\w.-]+\.(m?js|wasm|task)$/.test(file)) {
        return route.fulfill({path: path.join(studio, file)});
      }
      if (['renderer.js', 'renderer_bg.wasm'].includes(file)) return route.fulfill({path: path.join(renderer, file)});
      return route.abort();
    });
    await page.goto('http://localhost/');
    const {image, ...metrics} = await page.evaluate(async ({benchmark, synthetic}) => {
      const {default: init, Studio} = await import('/renderer.js');
      await init();
      const canvas = document.querySelector('canvas');
      const studio = await Studio.create(canvas);
      studio.load_aha(new Uint8Array(await (await fetch('/aha/aha.glb')).arrayBuffer()));
      const sheet = document.createElement('canvas');
      sheet.width = 3*600; sheet.height = 2*720;
      const ctx = sheet.getContext('2d', {willReadFrequently: true});
      let tick = 0;
      function draw(pose, zoom, advance = true) {
        if (advance) tick++;
        if (!studio.frame(tick * 1000/120, pose, {}, zoom)) throw new Error('Frame skipped');
      }
      const clip = t => ({bodyVisible: 1, armL: {upper:[20,10,0],lower:[0,-40*t,-100*t]},
        blinkL: .8*t, blinkR: .2*t, gazeX: -.3*t, yaw: 21*t, pitch: -8*t, open: .5*t});
      for (let frame = 0; frame <= 36; frame++) draw(clip(frame/36), 1);
      const views = [];
      for (const [row, zoom] of [1, .285].entries()) {
        for (const [col, viewYaw] of [0, 90, 180].entries()) {
          draw({...clip(1),viewYaw}, zoom, false);
          const x = col*600, y = row*720;
          ctx.drawImage(canvas,340,0,600,720,x,y,600,720);
          const pixels = new Uint32Array(ctx.getImageData(x,y,600,720).data.buffer);
          const count = pixels.reduce((n, p) => n + (p !== pixels[0]), 0);
          if (count < 8000) throw Error(`Missing avatar ${viewYaw} / ${zoom}`);
          // Orthographic front and rear silhouettes can have identical area.
          // Compare their actual color buffers, not just covered pixel counts.
          const fingerprint = pixels.reduce((n, p) => Math.imul(n ^ p, 16777619), 2166136261);
          views.push({count, fingerprint});
        }
      }
      const image = sheet.toDataURL().split(',')[1];
      // Read back both presets in the same view to catch a disabled vertex
      // stream, stale sorting indices, or a chain-only default.
      function sample(clothLow) {
        draw({...clip(1),viewYaw:180,clothLow}, .45);
        ctx.drawImage(canvas,370,0,540,720,0,0,540,720);
        return new Uint32Array(ctx.getImageData(0,0,540,720).data.buffer);
      }
      const surface = sample(false), chains = sample(true);
      const changed = surface.reduce((n, x, i) => n + (x !== chains[i]), 0);
      const gl = canvas.getContext('webgl2');
      const ext = gl?.getExtension('WEBGL_debug_renderer_info');
      const adapter = ext && gl.getParameter(ext.UNMASKED_RENDERER_WEBGL);
      const rates = [];
      if (benchmark) {
        // Feed synthetic frames through both local MediaPipe graphs. Measure
        // delivery on the captured video track while encoding the same stream.
        const portrait = new Image();
        portrait.src = synthetic || '/portrait.png';
        await portrait.decode();
        const crop = synthetic ? [0, 0, 480, 480] : [110, 0, 240, 240];
        const source = document.createElement('canvas');
        source.width = source.height = 480;
        const camera = source.getContext('2d');
        const paint = setInterval(() => {
          camera.save();
          camera.translate(240, 240);
          camera.rotate(.25 * Math.sin(performance.now()/360));
          camera.drawImage(portrait, ...crop, -240, -240, 480, 480);
          camera.restore();
        }, 1000/30);
        navigator.mediaDevices.getUserMedia = async () => source.captureStream(30);
        let fresh = 0, previous = -1;
        window.Worker = class extends Worker {
          constructor(...args) {
            super(...args);
            this.addEventListener('message', ({data}) => {
              if (data.pose?.faceVisible && data.time > previous) {
                previous = data.time;
                fresh++;
              }
            });
          }
        };
        const {mount} = await import('/tracking/tracking.js');
        const root = document.createElement('section');
        const tracker = mount(root, canvas, msg => { window.lastStatus = msg; });
        root.querySelector('button').click();
        const startup = performance.now();
        while (fresh < 10) {
          if (performance.now() - startup > 15000) throw Error(`Tracking startup failed: ${window.lastStatus}`);
          await new Promise(requestAnimationFrame);
        }
        const stream = canvas.captureStream(60);
        const [video] = stream.getVideoTracks();
        const reader = new MediaStreamTrackProcessor({track: video}).readable.getReader();
        let delivered = 0, stamp = -1, bytes = 0;
        const count = (async () => {
          for (;;) {
            const {value, done} = await reader.read();
            if (done) return;
            if (value.displayWidth !== 1280 || value.displayHeight !== 720) throw Error('Wrong capture dimensions');
            if (value.timestamp > stamp) delivered++;
            stamp = value.timestamp;
            value.close();
          }
        })();
        const recorder = new MediaRecorder(stream, {mimeType: 'video/webm;codecs=vp8'});
        recorder.ondataavailable = e => bytes += e.data.size;
        const stopped = new Promise(resolve => recorder.onstop = resolve);
        recorder.start(500);
        for (const clothLow of [false, true]) {
          const start = performance.now();
          const costs = [];
          let deliveryStart, freshStart, measured;
          while (performance.now() - start < 5000) {
            const now = await new Promise(requestAnimationFrame);
            const f = tracker.sample(now);
            // The head comes from MediaPipe; the cropped test fixture has no arms.
            f.bodyVisible = 1;
            f.bodyYaw = 20 * Math.sin(now / 290);
            f.armL = clip(.5 + .5 * Math.cos(now / 300)).armL;
            if (!measured && now - start >= 1000) {
              measured = performance.now();
              deliveryStart = delivered;
              freshStart = fresh;
            }
            const before = performance.now();
            if (!studio.frame(now, {...f, clothLow}, {}, .55)) throw Error('Dropped surface');
            if (measured) costs.push(performance.now() - before);
          }
          const elapsed = (performance.now() - measured)/1000;
          costs.sort((a,b) => a-b);
          rates.push({clothLow, delivered: (delivered - deliveryStart)/elapsed,
            fresh: (fresh - freshStart)/elapsed, p95: costs[Math.floor(costs.length*.95)]});
        }
        recorder.stop();
        await stopped;
        if (!bytes) throw Error('Empty video recording');
        await reader.cancel();
        await count;
        video.stop();
        tracker.destroy();
        clearInterval(paint);
      }
      studio.free();
      return {image, views, changed, adapter, rates};
    }, {benchmark: Boolean(portrait || synthetic), synthetic});
    if (process.env.CLOTH_PROOF) fs.writeFileSync(process.env.CLOTH_PROOF, Buffer.from(image, 'base64'));
    console.log(metrics);
    assert.deepEqual(errors, []);
    if (portrait || synthetic) {
      assert.equal(metrics.rates.length, 2);
      for (const rate of metrics.rates) {
        assert.ok(rate.delivered >= 30 && rate.fresh >= 15, `Recording floor missed: ${JSON.stringify(rate)}`);
      }
    }
    assert.ok(metrics.changed > 250, 'Garment presets produced indistinguishable output');
    assert.equal(new Set(metrics.views.map(v => v.fingerprint)).size, 6, 'Missing view change');
  } finally { await browser.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
