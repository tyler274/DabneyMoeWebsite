// node scripts/test-aha-2d.cjs <eye-ribbon.zip|aha-2d.zip>  (baseline replay)
// node scripts/test-aha-2d.cjs --tracked-arms <aha-2d.zip>  (automatic mapping only)
// VT_RENDERER_DIR may select an isolated Studio JS/WASM build. Requests stay in memory.
const {chromium} = require('playwright-core');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

(async () => {
  const tracked = process.argv[2] === '--tracked-arms';
  assert.equal(process.argv.length, tracked ? 4 : 3, 'Expected [--tracked-arms] <versioned local ZIP>');
  const file = fs.realpathSync(process.argv.at(-1));
  const fixture = file.endsWith('/eye-ribbon.zip');
  assert.match(file, fixture ? /\/fixture\/v\d+\/eye-ribbon\.zip$/ : /\/aha\/v\d+\/aha-2d\.zip$/);
  assert(!tracked || !fixture, 'Tracked arms require Aha, not the eye/ribbon fixture');
  const root = path.join(__dirname, '../public/vtuber/studio');
  const renderer = process.env.VT_RENDERER_DIR || root;
  // Keep durable archives read-only. Only the original temporary authoring workflow saves a preview.
  const preview = !tracked && /^\/tmp\/aha-studio-art-[a-zA-Z0-9]+\/(fixture|aha)\/v\d+$/.test(path.dirname(file));
  const scratch = fs.mkdtempSync('/tmp/aha-studio-art-');
  let browser;
  try {
    browser = await chromium.launch({executablePath: process.env.CHROMIUM, chromiumSandbox: true,
      env: {HOME: scratch, TMPDIR: scratch, PATH: process.env.PATH, XDG_RUNTIME_DIR: scratch,
        VT_BROWSER: process.env.VT_BROWSER,
        DBUS_SESSION_BUS_ADDRESS: 'disabled:', LIBGL_ALWAYS_SOFTWARE: '1'},
      args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--disable-webgpu', '--disable-background-networking',
        '--use-fake-device-for-media-stream', '--mute-audio']});
    const page = await browser.newPage({viewport: {width:1280, height:720}});
    const errors = [];
    page.on('pageerror', error => errors.push(String(error)));
    page.on('console', message => {if (message.type() === 'error') console.warn(message.text());});
    await page.route('**/*', route => {
      const url = new URL(route.request().url());
      if (url.origin !== 'http://localhost') return route.abort();
      if (url.pathname === '/') return route.fulfill({contentType:'text/html',body:'<canvas width="1280" height="720"></canvas>'});
      if (url.pathname === '/local.zip') return route.fulfill({path:file});
      if (!fixture && !tracked && url.pathname === '/reference.glb') return route.fulfill({path:path.join(root,'aha/aha.glb')});
      if (['/renderer.js','/renderer_bg.wasm'].includes(url.pathname)) return route.fulfill({path:path.join(renderer,url.pathname)});
      return route.abort();
    });
    await page.goto('http://localhost/');
    const result = await page.evaluate(async ({fixture, tracked, preview}) => {
      Object.defineProperty(navigator, 'gpu', {value:undefined});
      const {default:init, Studio} = await import('/renderer.js');
      await init();
      const canvas = document.querySelector('canvas');
      const studio = await Studio.create(canvas);
      const gl = canvas.getContext('webgl2');
      if (!gl) throw new Error('WebGL2 context required');
      const debug = gl.getExtension('WEBGL_debug_renderer_info');
      const bytes = new Uint8Array(await (await fetch('/local.zip')).arrayBuffer());
      studio.load_live_model('paper', bytes, 'model.model3.json');
      studio.select_avatar('paper');
      const info = JSON.parse(studio.avatar_info('paper'));
      if (!info.hasPhysics || info.kind !== 'cubism' || info.warnings.length || !info.motions.includes('Salute 1')) {
        throw new Error(JSON.stringify(info));
      }
      const sheet = document.createElement('canvas');
      sheet.width = 4*480; sheet.height = 2*720;
      const ctx = sheet.getContext('2d', {willReadFrequently:true});
      let tick = 0;
      function draw(pose = {}, speech = {}, slot = -1) {
        if (!studio.frame(++tick*1000/60, pose, speech, 1)) throw new Error('Studio refused frame');
        if (slot < 0) return;
        const x = slot%4*480, y = Math.floor(slot/4)*720;
        ctx.clearRect(x,y,480,720);
        ctx.drawImage(canvas,400,0,480,720,x,y,480,720);
        return ctx.getImageData(x,y,480,720).data;
      }
      const stats = pixels => {
        let x0=480, x1=0, y0=720, y1=0, ink=0, blue=0;
        for (let i=0; i<pixels.length; i+=4) {
          const [r,g,b,a] = pixels.subarray(i,i+4);
          if (a<32 || (r===pixels[0] && g===pixels[1] && b===pixels[2] && a===pixels[3])) continue;
          const x=i/4%480, y=Math.floor(i/1920);
          x0=Math.min(x,x0); x1=Math.max(x,x1); y0=Math.min(y,y0); y1=Math.max(y,y1); ink++;
          if (b>r+45 && g>r+30) blue++;
        }
        return {ink,blue,x0,y0,x1,y1};
      };
      function diff(a,b) {
        const bounds = new Uint8ClampedArray(a.length);
        for(let i=0;i<a.length;i+=4) {
          if ([0,1,2,3].some(k=> Math.abs(a[i+k]-b[i+k])>12)) bounds[i+3]=255;
        }
        return stats(bounds);
      }
      if (tracked) {
        // A freshly selected model, before any profile change, expression or motion.
        // AvatarFrame uses parent-relative rotation vectors in degrees. Avatar-left
        // is screen-right. Unequal joint excursions catch swapped or copied inputs.
        if (info.profile.expression || Object.keys(info.profile.values).length) throw Error('Non-neutral defaults');
        const sample = (pose, bodyVisible = 1) => draw({...pose, bodyVisible}, {}, 0);
        const rest = sample({});
        const poses = {
          ParamArmL: {armL:{upper:[0,0,41]}},
          ParamArmR: {armR:{upper:[0,0,-61.5]}},
          ParamElbowL: {armL:{lower:[0,0,69]}},
          ParamElbowR: {armR:{lower:[0,0,-46]}},
        };
        const channels = {}, joints = {};
        for (const [id, pose] of Object.entries(poses)) {
          channels[id] = info.profile.channels[id] ?? null;
          const pixels = sample(pose);
          const delta = diff(pixels, rest);
          // In the 480x720 crop the neutral cuffs hang below y=260 at
          // |x-center|>175. A sign error moves inward/down, never into this band.
          let lifted = 0;
          for (let y=80; y<260; y++) {
            for (let dx=176; dx<240; dx++) {
              const i = 4*(y*480 + (id.endsWith('L') ? 240+dx : 239-dx));
              if ([0,1,2].some(k => Math.abs(pixels[i+k]-rest[i+k])>12)) lifted++;
            }
          }
          joints[id] = {...delta, lifted};
        }
        // With both sides active, removing either one must leave the other intact.
        const mixed = {
          armL:{...poses.ParamArmL.armL, ...poses.ParamElbowL.armL},
          armR:{...poses.ParamArmR.armR, ...poses.ParamElbowR.armR},
        };
        const both = sample(mixed);
        const removeL = diff(sample({armR:mixed.armR}), both);
        const removeR = diff(sample({armL:mixed.armL}), both);
        // Half confidence must scale the angle exactly once, not the resulting pixels.
        const half = sample({armL:{upper:[0,0,82]}, armR:{lower:[0,0,-92]}}, .5);
        const halfError = diff(half, sample({...poses.ParamArmL, ...poses.ParamElbowR})).ink;
        // Keep the stale vectors on visibility loss; clearing them would not test gating.
        sample(mixed);
        const loss = diff(sample(mixed, 0), rest).ink;
        const reacquired = diff(sample(mixed), both).ink;
        const neutral = diff(sample({}), rest).ink;
        studio.free();
        return {metrics:{channels, joints, removeL, removeR, halfError, loss, reacquired, neutral}};
      }
      // Replay the same timestamped AvatarFrame inputs on the two render paths.
      function replay() {
        const neutral = draw({}, {}, 0);
        const left = draw({blinkL:1}, {}, 1);
        const right = draw({blinkR:1}, {}, 2);
        const gaze = draw({gazeX:1,gazeY:-1}, {}, 3);
        const speech = draw({}, {active:true,open:1,form:-.8}, 4);
        const torso = draw({bodyVisible:1,bodyYaw:30,bodyRoll:-18,bodyPitch:12}, {}, 5);
        const extremes = draw({yaw:-30,pitch:26,roll:25,bodyVisible:1,bodyYaw:25,blinkL:1,smile:1,
          gazeX:-1,gazeY:1,open:1,browL:1,browR:-1,armL:{upper:[0,0,80]},armR:{upper:[0,0,-75]}}, {}, 6);
        return {neutral, metrics:{neutral:stats(neutral),wink:stats(left),left:diff(left,neutral),
          right:diff(right,neutral),gaze:diff(gaze,neutral),speech:diff(speech,neutral),
          torso:diff(torso,neutral),combined:diff(extremes,neutral)}};
      }
      const {neutral,metrics} = replay();
      for(let i=0;i<6;i++) draw({yaw:5*i});
      const turn = draw({yaw:30}, {}, 7);
      for(let i=0;i<119;i++) draw({yaw:30});
      const held = draw({yaw:30}, {}, 7);
      const image = preview ? sheet.toDataURL().split(',')[1] : null;
      for(let i=0;i<120;i++) draw();
      const reset = draw({}, {}, 7);
      const configure = change => studio.set_profile('paper', JSON.stringify({...info.profile, ...change}));
      const presets = {};
      for (const expression of info.expressions) {
        configure({expression});
        presets[expression] = diff(draw({}, {}, 7), neutral).ink;
      }
      const arms = {};
      if (!fixture) {
        for (const side of ['L', 'R']) {
          for (const joint of ['Arm', 'Elbow']) {
            const name = `Param${joint}${side}`;
            configure({values:{[name]:.65}});
            arms[name] = diff(draw({}, {}, 7), neutral);
          }
        }
      }
      configure({});
      studio.play_motion('paper', 'Salute 1');
      for (let i=0;i<36;i++) draw();
      const motion = diff(draw({}, {}, 7), neutral).ink;
      // A time discontinuity must stop playback and reset all pendulums.
      tick += 90;
      const afterLoss = diff(draw({}, {}, 7), neutral).ink;
      const reacquired = diff(draw({blinkL:1}, {}, 7), neutral).ink;
      let reference;
      if (!fixture) {
        studio.load_aha(new Uint8Array(await (await fetch('/reference.glb')).arrayBuffer()));
        studio.select_avatar('aha');
        tick = 0;
        const three = replay().metrics;
        reference = Object.fromEntries(Object.entries(three).map(([key, value]) => [key, value.ink]));
        studio.select_avatar('paper');
        if (diff(draw({}, {}, 7), neutral).ink > 8) throw Error('Reselecting Aha 2D changed neutral');
      }
      studio.free();
      return {image, metrics:{adapter: debug && gl.getParameter(debug.UNMASKED_RENDERER_WEBGL),
        parameters:info.parameters.length, presets, arms, motion, afterLoss, reacquired, reference,
        ...metrics,swing:diff(turn,held),settled:diff(reset,neutral)}};
    }, {fixture, tracked, preview});
    assert.deepEqual(errors, []);
    if (preview) fs.writeFileSync(path.join(path.dirname(file),'replay.png'),Buffer.from(result.image,'base64'), {mode:0o600});
    const m=result.metrics;
    console.log(JSON.stringify(m,null,2));
    if (tracked) {
      for (const [name, delta] of Object.entries({...m.joints, removeL:m.removeL, removeR:m.removeR})) {
        assert(delta.ink>100, `${name}: no independent tracked motion (${delta.ink} changed pixels)`);
        assert(name.endsWith('L') ? delta.x0>=240 : delta.x1<240, `${name}: motion leaked across the midline`);
      }
      for (const side of ['L','R']) {
        const upper=m.joints['ParamArm'+side], lower=m.joints['ParamElbow'+side];
        // The upper arm reaches the shoulder socket near the center. An elbow
        // may lift a hand above the shoulder, but must not move the socket.
        const innerEdge = d => side==='L' ? d.x0-240 : 239-d.x1;
        assert(innerEdge(upper)+25<innerEdge(lower), `${side}: elbow motion must leave the shoulder at rest`);
        assert(upper.lifted>100 && lower.lifted>100, `${side}: expected an upward lift, not a downward rotation`);
      }
      assert(m.halfError<8, 'Arm confidence should scale each rotation once');
      assert(m.loss<8 && m.neutral<8 && m.reacquired<8, 'Loss, reacquisition or neutral recovery failed');
      return;
    }
    assert(m.neutral.ink>1000 && m.left.ink>5 && m.gaze.ink>5 && m.swing.ink>5 && m.combined.ink>5);
    assert.equal(m.parameters,fixture ? 4 : 24);
    assert.equal(Object.keys(m.presets).length,fixture ? 1 : 4);
    assert(Object.values(m.presets).every(n=>n>5) && m.motion>5 && m.afterLoss<8);
    assert.equal(m.reacquired, m.left.ink);
    if (!fixture) assert(m.reference.neutral>1000 && m.reference.combined>100 && m.reference.torso>100);
    if (fixture) {
      assert(m.neutral.blue>500 && m.wink.blue<5, 'Iris not clipped on wink');
      assert.equal(m.right.ink,0);
      assert(m.swing.y0>m.left.y1, 'Pendulum should move only below eye');
    } else {
      assert(m.right.ink>5 && m.speech.ink>5 && m.torso.ink>100);
      for (const name of ['ParamArm','ParamElbow']) {
        const l = m.arms[name+'L'], r = m.arms[name+'R'];
        assert(l.ink>100 && r.ink>100 && l.x0>r.x1, `Mirrored ${name} change crossed the center`);
      }
      assert(m.left.x0>m.right.x1, 'Winks should change opposite eyes independently');
      assert(m.speech.y0>m.left.y1, 'Speech should not affect the eyes');
    }
    assert(m.settled.ink<Math.max(10,m.swing.ink*.05), 'Pendulums have not settled');
  } finally {
    await browser?.close();
    fs.rmSync(scratch, {recursive:true, force:true});
  }
})().catch(error=>{console.error(error); process.exitCode=1;});
