// Run against an isolated wasm-bindgen --target web build. Optional exports
// must be authorized local files. No request is sent to a network server.
const assert = require('node:assert/strict');
const path = require('node:path');
const { chromium } = require('playwright-core');

async function main() {
  const dir = process.env.RENDERER_DIR || path.resolve(__dirname, '../public/vtuber/studio');
  const root = 'http://127.0.0.1:8786/';
  const assets = new Map([
    ['renderer.js', path.join(dir, 'renderer.js')], ['renderer_bg.wasm', path.join(dir, 'renderer_bg.wasm')],
    ['avatars.js', path.resolve(__dirname, '../public/vtuber/studio/avatars.js')],
    ['rig.glb', path.resolve(__dirname, '../public/vtuber/studio/aha/aha.glb')],
  ]);
  if (process.env.LIVE2D_ZIP) assets.set('model.zip', process.env.LIVE2D_ZIP);
  if (process.env.STUDIO_VRM) assets.set('model.vrm', process.env.STUDIO_VRM);
  const backend = process.env.BACKEND || 'webgl2';
  assert.ok(['webgpu', 'webgl2'].includes(backend), `Unknown backend: ${backend}`);
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || 'chromium',
    chromiumSandbox: true, args: ['--enable-gpu', backend === 'webgpu' ? '--enable-unsafe-webgpu' : '--disable-webgpu'] });
  console.log(`Chromium ${browser.version()}, requested ${backend}`);
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', e => { console.error(e); errors.push(e.message); });
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text());
      if (['error', 'warning', 'info'].includes(message.type())) console.log(message.text());
    });
    await page.route('**/*', route => {
      const url = route.request().url();
      if (url === root) return route.fulfill({ contentType: 'text/html', body: '<canvas width="1280" height="720"></canvas><div id="avatars"></div>' });
      const file = url.startsWith(root) && assets.get(url.slice(root.length));
      if (file) return route.fulfill({ path: file });
      errors.push(`Unexpected request: ${url}`);
      return route.abort();
    });
    await page.goto(root);
    const results = await page.evaluate(async ({ backend, cubism, vrm }) => {
      const { default: init, Studio } = await import('./renderer.js');
      const { mountAvatars } = await import('./avatars.js');
      await init();
      const canvas = document.querySelector('canvas');
      const renderer = await Studio.create(canvas);
      // Inspect the configured canvas, not an unrelated probe adapter. A WebGPU
      // request can silently fall back to WebGL2 when adapter creation fails.
      const gl = canvas.getContext('webgl2');
      const actual = gl ? 'webgl2' : 'webgpu';
      let adapter, software;
      if (gl) {
        const ext = gl.getExtension('WEBGL_debug_renderer_info');
        adapter = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : 'unavailable';
      } else {
        const device = canvas.getContext('webgpu').getConfiguration().device;
        device.addEventListener('uncapturederror', e => console.error(e.error.message));
        const info = device.adapterInfo;
        adapter = [info.vendor, info.architecture, info.device, info.description].filter(Boolean).join(' ');
        software = info.isFallbackAdapter;
      }
      const kind = software || /swiftshader|llvmpipe|lavapipe|software/i.test(adapter) ? 'software'
        : /nvidia|amd|intel|apple|qualcomm|radeon|geforce/i.test(adapter) ? 'hardware' : 'unknown';
      console.info(`Actual ${actual} (${kind}): ${adapter}`);
      if (actual !== backend) throw Error(`Requested ${backend} unavailable, got ${actual}`);
      const get = async name => new Uint8Array(await (await fetch(name)).arrayBuffer());
      const info = id => JSON.parse(renderer.avatar_info(id));
      const check = (v, label) => { if (!v) throw Error(label); };
      function rejects(fn) {
        try { fn(); } catch (e) { if (e instanceof WebAssembly.RuntimeError) throw e; return; }
        throw Error('Invalid model input accepted');
      }
      const ctx = new OffscreenCanvas(1280, 720).getContext('2d', { willReadFrequently: true });
      let clock = 10;
      function draw(pose = {}) {
        check(renderer.frame(clock += 16, pose, {}, 1), 'No frame');
        ctx.clearRect(0, 0, 1280, 720);
        ctx.drawImage(canvas, 0, 0);
        return ctx.getImageData(0, 0, 1280, 720).data;
      }
      function metrics(a, b) {
        let visible = 0, changed = 0;
        for (let i = 0; i < a.length; i += 4) {
          if (a[i + 3] > 0) visible++;
          if (Math.abs(a[i] - b[i]) + Math.abs(a[i + 3] - b[i + 3]) > 8) changed++;
        }
        return { alpha: a[3], visible, changed };
      }
      const results = {};
      const glb = await get('rig.glb');
      renderer.load_aha(glb);
      renderer.set_transparent(true);
      renderer.load_3d('manual', glb, false);
      renderer.select_avatar('manual');
      const manual = info('manual');
      const head = manual.skeleton.findIndex(n => n.name === 'Head_M');
      check(head >= 0, 'Missing head');
      const profile = { ...manual.profile, bones: { head } };
      renderer.set_profile('manual', JSON.stringify(profile));
      const pose = { yaw: 28, pitch: 8 };
      const neutral = draw();
      results.manual = metrics(neutral, draw(pose));
      rejects(() => renderer.load_3d('manual', new Uint8Array(20), false));
      rejects(() => renderer.load_3d('manual', glb, true));
      rejects(() => renderer.set_profile('manual', '{"bones":{"head":999999}}'));
      rejects(() => renderer.select_avatar('missing'));
      check(info('manual').profile.bones.head === head && metrics(neutral, draw()).changed === 0, 'Failed replacement changed working model');
      renderer.select(false);
      renderer.remove_avatar('manual');
      rejects(() => info('manual'));
      let onReport;
      const library = mountAvatars(document.getElementById('avatars'), renderer, message => {
        if (message !== 'Opening local avatar...') onReport?.(message);
      });
      const event = (id, kind) => document.dispatchEvent(new CustomEvent('studio-avatar-change', { detail: { id, kind } }));
      function openFile(name) {
        const input = document.getElementById('avatar-file');
        const files = new DataTransfer();
        files.items.add(new File([glb], name));
        input.files = files.files;
        return new Promise((resolve, reject) => {
          const timeout = setTimeout(() => reject(Error(`Import timeout: ${name}`)), 10000);
          onReport = message => { clearTimeout(timeout); resolve(message); };
          input.dispatchEvent(new Event('change', { bubbles: true }));
        });
      }
      check(await openFile('test.glb') === 'Local avatar ready', 'GLB file import');
      const imported = library.getState().id;
      renderer.select(false); event('aha', 'aha');
      check((await openFile('test.vrm')).startsWith('Avatar:') && library.getState().id === 'aha', 'Renamed GLB accepted as VRM');
      renderer.remove_avatar(imported);
      library.restore({ id: imported, profiles: { [imported]: { bones: { head: 999999 } } } });
      check((await openFile('test.glb')).startsWith('Avatar:') && library.getState().id === 'aha', 'Invalid relink changed selection');
      rejects(() => info(imported));
      library.restore({ id: 'aha', profiles: {} });
      if (cubism) {
        const zip = await get('model.zip');
        const paths = JSON.parse(renderer.live_models(zip));
        renderer.load_live_model('live', zip, paths[0]);
        renderer.select(true); event('live', 'cubism');
        const live = info('live');
        const state = JSON.parse(JSON.stringify(library.getState()));
        check(state.id === 'live' && JSON.stringify(state).length < 256 * 1024, 'Bad library state');
        library.restore(state);
        const base = draw();
        results.cubism = metrics(base, draw({ ...pose, blinkL: 1, open: 0.8 }));
        rejects(() => renderer.load_live(new Uint8Array([0])));
        check(info('live').kind === 'cubism' && library.getState().id === 'live', 'Cubism replacement changed active avatar');
        if (live.expressions.length) {
          renderer.set_profile('live', JSON.stringify({ ...live.profile, expression: live.expressions[0] }));
          results.expression = metrics(base, draw());
        }
        if (live.motions.length) {
          renderer.set_profile('live', JSON.stringify(live.profile));
          renderer.play_motion('live', live.motions[0]);
          for (let i = 0; i < 15; i++) renderer.frame(clock += 50, {}, {}, 1);
          results.motion = metrics(base, draw());
        }
      }
      if (vrm) {
        renderer.load_3d('vrm', await get('model.vrm'), true);
        renderer.select_avatar('vrm');
        const model = info('vrm');
        check(model.kind === 'vrm' && model.meta.authors.length && model.meta.licenseUrl, 'No usage metadata');
        const base = draw();
        rejects(() => renderer.load_3d('vrm', glb, true));
        check(info('vrm').kind === 'vrm' && library.getState().id === 'vrm', 'VRM replacement changed active avatar');
        results.vrm = metrics(base, draw({ ...pose, gazeX: 0.8, blinkL: 1, open: 0.7 }));
      }
      renderer.select(false); event('aha', 'aha');
      check(library.getState().id === 'aha', 'Compatibility controls out of sync');
      library.destroy();
      renderer.set_transparent(false);
      check(draw()[3] === 255, 'Opaque clear failed');
      if (gl) {
        const loss = gl.getExtension('WEBGL_lose_context');
        check(loss, 'Cannot simulate WebGL context loss');
        loss.loseContext();
        for (const action of [() => renderer.load_aha(glb), () => renderer.load_3d('manual', glb, false), () => draw()]) {
          try { action(); throw Error('Lost context accepted'); }
          catch (error) { if (!String(error).includes('WebGL2 context lost')) throw error; }
        }
        console.info('WebGL2 context loss rejected without a WASM trap');
      }
      renderer.free();
      return results;
    }, { backend, cubism: assets.has('model.zip'), vrm: assets.has('model.vrm') });
    console.log(results);
    for (const [name, value] of Object.entries(results)) {
      assert.equal(value.alpha, 0, `${name} transparent clear`);
      assert.ok(value.visible > 10 && value.changed > 0, name);
    }
    assert.deepEqual(errors, []);
  } finally { await browser.close(); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
