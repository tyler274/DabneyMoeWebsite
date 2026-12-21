// Set STUDIO_URL to a local server, CHROMIUM to the browser, and optionally LIVE2D_ZIP to an authorized model.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');

async function verify() {
  const url = new URL(process.env.STUDIO_URL || 'http://127.0.0.1:8178/vtuber/studio/');
  assert(['localhost', '127.0.0.1'].includes(url.hostname));
  const backend = process.env.BACKEND || 'webgl2';
  assert(['webgl2', 'webgpu'].includes(backend));
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || 'chromium',
    chromiumSandbox: true, headless: !process.env.HEADED,
    args: ['--enable-gpu', '--use-fake-device-for-media-stream',
      ...(backend === 'webgpu' ? ['--enable-unsafe-webgpu'] : ['--disable-webgpu'])] });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.context().route('**/*', route => {
      const req = route.request();
      if (req.method() === 'GET' && new URL(req.url()).origin === url.origin) return route.continue();
      errors.push(req.url()); return route.abort();
    });
    await page.addInitScript(() => {
      const getContext = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function(type, ...args) {
        const context = getContext.call(this, type, ...args);
        if (context && ['webgl2', 'webgpu'].includes(type) && this.width === 1280 && this.height === 720) {
          window.backend = type;
          window.renderSurface = this;
        }
        return context;
      };
      window.requests = 0;
      navigator.mediaDevices.getUserMedia = () => { window.requests++; throw Error('Unexpected device request'); };
    });
    await page.route('**/aha/aha.glb', route => route.fulfill({ status: 503 }), { times: 1 });
    await page.goto(url.href);
    await page.waitForFunction(() => /HTTP 503/.test(document.querySelector('#state')?.textContent));
    assert.equal(await page.evaluate(() => window.requests), 0);
    assert.equal(await page.locator('#list-mics, #tracking button').count(), 0);
    await page.reload();
    await page.waitForFunction(() => /3D|unavailable|failed/.test(document.querySelector('#state')?.textContent));
    assert.equal(await page.innerText('#state'), 'Aha · 3D');
    console.log('Rendering backend', await page.evaluate(() => window.backend));
    assert.equal(await page.evaluate(() => window.backend), backend);
    assert.equal(await page.evaluate(() => !renderSurface.isConnected && document.querySelectorAll('canvas').length === 1 &&
      !!document.querySelector('#program').getContext('2d')), true);
    for (const [mode, expected] of [['transparent', [0, 0, 0, 0]], ['chroma', [0, 255, 0, 255]], ['solid', [48, 52, 81, 255]]]) {
      await page.selectOption('#background', mode);
      const corner = await page.evaluate(async () => {
        await new Promise(requestAnimationFrame);
        await new Promise(requestAnimationFrame);
        return [...document.querySelector('#program').getContext('2d').getImageData(0, 0, 1, 1).data];
      });
      assert.deepEqual(corner, expected, `${mode} must reach the program, not only the CSS preview`);
    }
    assert.equal(await page.evaluate(() => window.requests), 0);
    await page.setInputFiles('#archive', { name: 'broken.zip', mimeType: 'application/zip', buffer: Buffer.from('invalid') });
    await page.waitForFunction(() => /Cannot open ZIP/.test(document.querySelector('#state').textContent));
    await page.click('#aha');
    const canvas = await page.locator('canvas').elementHandle();
    async function poses() {
      const metrics = await canvas.evaluate(async c => {
        const buffer = new OffscreenCanvas(1280, 720);
        const ctx = buffer.getContext('2d', { willReadFrequently: true });
        const next = () => new Promise(requestAnimationFrame);
        const changes = {};
        let neutral;
        // Test facial controls before moving the head, so settling hair can't
        // masquerade as a successful wink or smile.
        for (const key of ['', 'gaze', 'wink', 'winkRight', 'blink', 'brow', 'smile', 'open', 'turn', '']) {
          document.querySelector('#pose').value = key;
          await next(); await next();
          if (!key && neutral) {
            // The turn leaves residual hair motion after the face is neutral.
            const start = performance.now();
            while (performance.now() - start < 2000) await next();
          }
          ctx.drawImage(c, 0, 0);
          const pixels = ctx.getImageData(0, 0, c.width, c.height).data;
          let changed = 0;
          for (let i = 0; i < pixels.length; i += 4) {
            if (Math.abs(pixels[i] - (neutral ? neutral[i] : pixels[0])) > 8) changed++;
          }
          changes[key || (neutral ? 'reset' : 'neutral')] = changed;
          neutral ??= pixels;
        }
        return changes;
      });
      console.log(metrics);
      return metrics;
    }
    const aha = await poses();
    assert.equal(aha.reset, 0);
    for (const [key, count] of Object.entries(aha)) if (key !== 'reset') assert.ok(count > 0, key);
    if (process.env.LIVE2D_ZIP) {
      await page.setInputFiles('#archive', process.env.LIVE2D_ZIP);
      await page.waitForFunction(() => !document.querySelector('#live').disabled);
      const live = await poses();
      assert.ok(live.neutral && live.turn && live.open);
      for (let i = 0; i < 3; i++) {
        await page.click('#aha'); await page.click('#live');
        assert.ok(await canvas.evaluate(c => document.querySelector('canvas') === c));
      }
      await page.click('#aha');
    } else console.log('Skipped local Live2D fixture, set LIVE2D_ZIP');
    console.log('GPU', await page.evaluate(async () => {
      if (window.backend === 'webgpu') {
        const adapter = await navigator.gpu.requestAdapter();
        return [adapter.info.vendor, adapter.info.architecture];
      }
      const gl = document.createElement('canvas').getContext('webgl2');
      const debug = gl?.getExtension('WEBGL_debug_renderer_info');
      return debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : 'Unavailable';
    }));
    const fps = await page.evaluate(async () => {
      const values = [];
      for (let i = 0; i < 5; i++) {
        await new Promise(resolve => new MutationObserver((_, obs) => { obs.disconnect(); resolve(); })
          .observe(document.querySelector('#rate'), { childList: true }));
        values.push(Number(document.querySelector('#rate').textContent.match(/(\d+) fps/)[1]));
      }
      return values;
    });
    console.log('720p submitted frames per second', fps);
    assert.deepEqual(errors, []);
    assert.ok(Math.min(...fps) >= 30, 'Below the 30 fps target');
  } finally { await browser.close(); }
}
verify().catch(error => { console.error(error); process.exitCode = 1; });
