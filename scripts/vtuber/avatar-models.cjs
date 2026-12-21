// Run with STUDIO_RENDERER_DIR pointing to an isolated wasm-bindgen --target web build.
// Optional local-only fixtures: STUDIO_HARU_ZIP (CubismWebSamples Haru), STUDIO_SEED_VRM (Seed-san).
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const path = require('node:path');
const dir = process.env.STUDIO_RENDERER_DIR || path.resolve('public/vtuber/studio');
const assets = {
  '/renderer.js': path.join(dir, 'renderer.js'),
  '/renderer_bg.wasm': path.join(dir, 'renderer_bg.wasm'),
  '/aha.glb': path.resolve('public/vtuber/studio/aha/aha.glb'),
  '/sample.vrm': process.env.STUDIO_SEED_VRM,
  '/sample.zip': process.env.STUDIO_HARU_ZIP,
};

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM,
    args: ['--enable-unsafe-swiftshader', '--disable-webgpu', '--use-angle=swiftshader'] });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(String(error)));
    page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
    await page.route('**/*', route => {
      const url = new URL(route.request().url());
      if (url.origin !== 'http://localhost') return route.abort();
      if (url.pathname === '/') return route.fulfill({ contentType: 'text/html', body:
        '<canvas width="1280" height="720"></canvas><div id="avatar-tools"></div>' });
      if (assets[url.pathname]) return route.fulfill({ path: assets[url.pathname] });
      return route.abort();
    });
    await page.goto('http://localhost/');
    const adapter = await page.evaluate(async () => {
      const { default: init, Studio, mountAvatars } = await import('/renderer.js');
      await init();
      const canvas = document.querySelector('canvas');
      const studio = window.studio = await Studio.create(canvas);
      window.bytes = async path => new Uint8Array(await (await fetch(path)).arrayBuffer());
      window.changed = [];
      document.addEventListener('studio-avatar-change', e => changed.push(e.detail));
      window.messages = [];
      studio.load_aha(await bytes('/aha.glb'));
      studio.set_transparent(true);
      window.tools = mountAvatars(document.querySelector('#avatar-tools'), studio, s => messages.push(s));
      const sample = document.createElement('canvas');
      sample.width = 320; sample.height = 180;
      const ctx = sample.getContext('2d', { willReadFrequently: true });
      let time = 1;
      window.draw = (pose = {}, jump = 16) => {
        if (!studio.frame(time += jump, pose, {}, 1)) throw Error('No frame');
        ctx.clearRect(0, 0, 320, 180);
        ctx.drawImage(canvas, 0, 0, 320, 180);
        const data = ctx.getImageData(0, 0, 320, 180).data;
        let opaque = 0, checksum = 0;
        for (let i = 3; i < data.length; i += 4) {
          opaque += Number(data[i] > 0);
          checksum = (checksum + data[i-3] * i + data[i-1]) >>> 0;
        }
        if (opaque < 40 || opaque === data.length / 4) throw Error(`Unexpected avatar coverage: ${opaque}`);
        return checksum;
      };
      draw();
      const gl = canvas.getContext('webgl2');
      const ext = gl?.getExtension('WEBGL_debug_renderer_info');
      return ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : 'unavailable';
    });
    console.log(`Chromium ${browser.version()}, WebGL2: ${adapter}`);
    assert.match(adapter, /swiftshader/i, 'Expected the software WebGL2 fixture');
    const result = await page.evaluate(async () => {
      studio.load_3d('mapped', await bytes('/aha.glb'), false);
      studio.select_avatar('mapped');
      const info = JSON.parse(studio.avatar_info('mapped'));
      const head = info.skeleton.findIndex(n => n.name === 'Head_M');
      const profile = info.profile;
      profile.bones.head = head;
      studio.set_profile('mapped', JSON.stringify(profile));
      const resting = draw(), turned = draw({ yaw: 30 });
      let rejected = 0;
      for (const action of [
        () => studio.load_3d('mapped', new Uint8Array([1]), false),
        () => studio.load_live(new Uint8Array([0])),
        () => studio.select_avatar('missing'),
        () => studio.set_profile('mapped', '{"bones":{"head":99999}}'),
        () => studio.remove_avatar('mapped'),
      ]) { try { action(); } catch { rejected++; } }
      const after = draw({ yaw: 30 }, 1000);
      studio.select(false);
      studio.remove_avatar('mapped');
      return { resting, turned, rejected, after };
    });
    assert.equal(result.rejected, 5);
    assert.notEqual(result.resting, result.turned);
    assert.equal(result.after, result.turned);
    console.log('Manual GLB retarget, failed replacement, transparent output', result);
    if (assets['/sample.zip']) {
      const result = await page.evaluate(async () => {
        const data = await bytes('/sample.zip');
        const [path] = JSON.parse(studio.live_models(data));
        studio.load_live_model('live', data, path);
        studio.select(true);
        document.dispatchEvent(new CustomEvent('studio-avatar-change', { detail: { id: 'live', kind: 'cubism' } }));
        const info = JSON.parse(studio.avatar_info('live'));
        const neutral = draw(), wink = draw({ blinkL: 1 });
        info.profile.expression = 'F01';
        info.profile.channels.ParamAngleX = 'ParamAngleY';
        info.profile.boost = 0.5;
        studio.set_profile('live', JSON.stringify(info.profile));
        studio.play_motion('live', 'Idle 1');
        for (let i = 0; i < 6; i++) draw({}, 100);
        const motion = draw();
        studio.play_motion('live', '');
        return { neutral, wink, motion, parameters: info.parameters.length };
      });
      assert.notEqual(result.neutral, result.wink);
      assert.notEqual(result.neutral, result.motion);
      assert.ok(result.parameters > 5);
      await page.locator('label').filter({ hasText: /^Expression/ }).locator('select').selectOption('F01', { timeout: 4000 });
      assert.equal(await page.evaluate(() => tools.getState().profiles.live.expression), 'F01');
      await page.getByText('Parameters and remapping', { exact: true }).click();
      await page.locator('summary').filter({ hasText: /ParamAngleX$/ }).first().click();
      await page.locator('label').filter({ hasText: /^Tracking/ }).locator('select:visible').first().selectOption('ParamAngleZ', { timeout: 4000 });
      assert.equal(await page.evaluate(() => tools.getState().profiles.live.channels.ParamAngleX), 'ParamAngleZ');
      console.log('Cubism Haru, Ayagami expressions and motion', result);
    }
    if (assets['/sample.vrm']) {
      await page.setInputFiles('#avatar-file', assets['/sample.vrm']);
      await page.waitForFunction(() => changed.some(e => e.kind === 'vrm') || messages.some(s => s.startsWith('Avatar:')));
      const report = await page.evaluate(() => ({ id: tools.getState().id, messages }));
      assert.match(report.id, /^avatar-[0-9a-f]{64}$/, JSON.stringify(report));
      const result = await page.evaluate(() => {
        const state = tools.getState(), id = state.id;
        const model = JSON.parse(studio.avatar_info(id));
        const neutral = draw(), pose = draw({ blinkL: 1, open: 1, yaw: 20, gazeX: 1 });
        const profile = state.profiles[id];
        profile.expression = 'happy';
        profile.speed = 0.8;
        tools.restore(JSON.parse(JSON.stringify(state)));
        const restored = tools.getState().profiles[id];
        return { neutral, pose, expression: restored.expression, name: model.meta.name, springs: profile.springs.length };
      });
      assert.notEqual(result.neutral, result.pose);
      assert.equal(result.expression, 'happy');
      assert.ok(result.springs > 0);
      console.log('VRM 1.0, spring chains, Leptos state round trip', result);
    }
    assert.equal(await page.evaluate(() => { tools.destroy(); studio.free(); return document.querySelector('#avatar-tools').childElementCount; }), 0);
    assert.deepEqual(errors, []);
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
