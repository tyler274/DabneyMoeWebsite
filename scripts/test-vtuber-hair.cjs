// See docs/vtuber-hair.md for prerequisites, camera angles and thresholds.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

(async () => {
  const backend = process.env.HAIR_BACKEND;
  const args = ['--enable-gpu'];
  if (backend === 'webgpu') args.push('--enable-unsafe-webgpu');
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM,
    chromiumSandbox: true, headless: !process.env.HEADED, args });
  try {
    const page = await browser.newPage({ viewport: {width: 1280, height: 720} });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.route('http://localhost/**', route => {
      const file = new URL(route.request().url()).pathname.slice(1);
      if (!file) return route.fulfill({ contentType: 'text/html', body: '<canvas width="1280" height="720"></canvas>' });
      if (!['renderer.js', 'renderer_bg.wasm', 'aha/aha.glb'].includes(file)) return route.abort();
      return route.fulfill({path: path.join(__dirname, '../public/vtuber/studio', file)});
    });
    await page.goto(process.env.HAIR_SKIP_BENCH ? 'http://localhost/?proof' : 'http://localhost/');
    const result = await page.evaluate(async backend => {
      if (backend === 'webgl2') Object.defineProperty(navigator, 'gpu', {value: undefined});
      const {default: init, Studio} = await import('/renderer.js');
      await init();
      const canvas = document.querySelector('canvas');
      let oblique = false, rear = false, rotated = 0, palette, capturePalette = false;
      // Rotate the orthographic view, not the avatar or its collision geometry.
      const write = globalThis.GPUQueue?.prototype.writeBuffer;
      const upload = WebGL2RenderingContext.prototype.bufferSubData;
      function rotate(data) {
        if (oblique && data.byteLength === 400 * 64) {
          rotated++;
          const m = new Float32Array(data.buffer, data.byteOffset, data.byteLength / 4).slice();
          const angle = rear ? Math.PI : 0.95;
          const c = Math.cos(angle), s = Math.sin(angle), scale = 2 / (0.64 * 16 / 9);
          for (let i = 0; i < m.length; i += 4) {
            const x = m[i] / scale, z = (0.5 * m[i+3] - m[i+2]) * 6;
            m[i] = (c*x + s*z) * scale;
            if (rear) {
              // Fit the entire 1.4 m cascade into the rear proof, not just the collar.
              m[i] *= 0.64 / 1.8;
              m[i+1] = (m[i+1]*0.32 + (1.362-0.95)*m[i+3]) / 0.9;
            }
            m[i+2] = 0.5*m[i+3] - (c*z - s*x)/6;
          }
          if (capturePalette) palette = Array.from(m);
          data = new Uint8Array(m.buffer);
        }
        return data;
      }
      WebGL2RenderingContext.prototype.bufferSubData = function(target, offset, data, ...args) {
        return upload.call(this, target, offset, rotate(data), ...args);
      };
      if (write) GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...args) {
        return write.call(this, buffer, offset, rotate(data), ...args);
      };
      const renderer = await Studio.create(canvas);
      const gl = canvas.getContext('webgl2');
      const api = gl ? 'webgl2' : 'webgpu';
      if (backend && api !== backend) throw Error(`Requested ${backend}, got ${api}`);
      const debug = gl?.getExtension('WEBGL_debug_renderer_info');
      const gpu = gl ? null : (await navigator.gpu.requestAdapter())?.info;
      const adapter = debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL)
        : gpu && {vendor: gpu.vendor, architecture: gpu.architecture, fallback: gpu.isFallbackAdapter};
      renderer.load_aha(new Uint8Array(await (await fetch('/aha/aha.glb')).arrayBuffer()));
      const sheet = document.createElement('canvas');
      sheet.width = 3 * 420; sheet.height = 2 * 500;
      const ctx = sheet.getContext('2d', {willReadFrequently: true});
      let tick = 0;
      const draw = pose => {
        if (!renderer.frame(++tick * 1000 / 60, pose, {}, 1)) throw Error('No frame');
      };
      function capture(i, label) {
        const x = i % 3 * 420, y = Math.floor(i / 3) * 500;
        ctx.drawImage(canvas, 430, 0, 420, 500, x, y, 420, 500);
        ctx.fillStyle = '#202030'; ctx.fillRect(x, y, 420, 26);
        ctx.fillStyle = 'white'; ctx.font = '16px sans-serif'; ctx.fillText(label, x + 8, y + 19);
        return ctx.getImageData(x,y+26,420,474).data;
      }
      const diff = (a,b) => a.reduce((n,v,i) => n + (i%4===0 && Math.abs(v-b[i])>8),0);
      draw({}); const neutral = capture(0,'Neutral');
      for (let i=1; i<=6; i++) draw({yaw:i*5});
      const turn = capture(1,'30° turn in 100 ms');
      for (let i=0; i<120; i++) draw({yaw:30});
      const still = capture(2,'Same turn, held 2 s');
      for (let i=1; i<=9; i++) draw({yaw:30-i*30/9, roll:i*3});
      const tilt = capture(3,'27° tilt');
      for (let i=0; i<120; i++) draw({roll:27});
      const held = capture(4,'Same tilt, held 2 s');
      for (let i=1; i<=9; i++) draw({roll:27-i*3});
      for (let i=0; i<180; i++) draw({});
      const settled = capture(5,'Neutral after 3 s');
      const poses = [{roll:27}, {roll:-27}, {pitch:-25}, {yaw:30,roll:23,pitch:-18}, {yaw:-30,roll:-23,pitch:-18}, {pitch:20}];
      for (let i=0; i<poses.length; i++) {
        oblique = i >= 3;
        draw(poses[i]); tick += 120;
        // Export the held bottom-left view for projecting GLB vertices in screen space.
        capturePalette = i === 3;
        draw(poses[i]);
        capturePalette = false;
        capture(i, `${oblique ? 'Oblique ' : ''}${JSON.stringify(poses[i])}`);
      }
      const image = sheet.toDataURL().split(',')[1];
      const preview = document.createElement('canvas');
      const previewCtx = preview.getContext('2d');
      function illustration(source, second, y, w, h) {
        preview.width = 840;
        preview.height = Math.round(420 * h / w);
        for (const side of [0, 1]) {
          previewCtx.drawImage(source, second * side * w, y, w, h, side * 420, 0, 420, preview.height);
        }
        return preview.toDataURL('image/webp', 0.92).split(',')[1];
      }
      const frontPreview = illustration(sheet, 1, 526, 420, 474);
      const checks = [];
      capturePalette = true;
      for (const yaw of [30, -30, 27, 33, -27, -33]) {
        const pose = {yaw, roll:23*Math.sign(yaw), pitch:-18};
        for (const mode of ['reset', 'hold']) {
          tick += 120;
          if (mode === 'hold') {
            draw({});
            for (let i=1; i<=18; i++) draw({yaw:yaw*i/18, roll:pose.roll*i/18, pitch:-18*i/18});
            for (let i=0; i<119; i++) draw(pose);
          }
          draw(pose);
          ctx.drawImage(canvas,430,300,420,170,0,0,420,170);
          ctx.drawImage(canvas,0,0,1,1,0,0,1,1);
          const pixels = ctx.getImageData(0,0,420,170).data;
          checks.push({yaw, mode, palette, pixels: btoa(Array.from(pixels, n => String.fromCharCode(n)).join(''))});
        }
      }
      capturePalette = false;
      rear = true;
      const back = document.createElement('canvas');
      back.width = 3*640; back.height = 2*720;
      const backCtx = back.getContext('2d', {willReadFrequently: true});
      for (const [i, pose] of [poses[0], {}, poses[1], poses[3], poses[5], poses[4]].entries()) {
        tick += 120;
        draw(pose);
        const x = (i%3)*640, y = Math.floor(i/3)*720;
        backCtx.drawImage(canvas,320,0,640,720,x,y,640,720);
        // Require a rendered lower cascade on both sides, outside the torso.
        const rgba = backCtx.getImageData(x,y,640,720).data;
        const pixels = new Uint32Array(rgba.buffer);
        for (const start of [0, 440]) {
          let covered = 0;
          for (let row=400; row<590; row++) {
            for (let col=start; col<start+200; col++) {
              if (pixels[row*640+col] !== pixels[0]) covered++;
            }
          }
          if (covered < 500) throw Error(`Missing rear hair in pose ${i}, side ${start}`);
        }
        backCtx.fillStyle = '#202030'; backCtx.fillRect(x,y,640,30);
        backCtx.font = '18px sans-serif'; backCtx.fillStyle = 'white';
        backCtx.fillText(i === 1 ? 'Neutral' : JSON.stringify(pose),x+10,y+21);
      }
      const rearImage = back.toDataURL().split(',')[1];
      const rearPreview = illustration(back, 2, 30, 640, 690);
      const fps = [];
      if (write) GPUQueue.prototype.writeBuffer = write;
      WebGL2RenderingContext.prototype.bufferSubData = upload;
      if (!rotated) throw Error('Oblique view did not intercept the skinning palette');
      for (let run=0; run<5 && !location.search; run++) {
        const start = performance.now(); let frames = 0;
        while (performance.now()-start < 1000) {
          await new Promise(requestAnimationFrame);
          draw({yaw:30*Math.sin(tick/10),roll:15*Math.cos(tick/20)}); frames++;
        }
        fps.push(Math.round(frames*1000/(performance.now()-start)));
      }
      return {api, adapter, palette: checks[0].palette, image, rearImage, frontPreview, rearPreview, checks, fps, turn:diff(turn,still), tilt:diff(tilt,held), reset:diff(neutral,settled)};
    }, backend);
    const {image, rearImage, frontPreview, rearPreview, palette, checks, ...metrics} = result;
    fs.writeFileSync(process.env.HAIR_REAR_PROOF || '/tmp/aha-hair-rear.png', Buffer.from(rearImage, 'base64'));
    if (process.env.HAIR_PALETTE) fs.writeFileSync(process.env.HAIR_PALETTE, JSON.stringify(palette));
    fs.writeFileSync(process.env.HAIR_PROOF || '/tmp/aha-hair.png', Buffer.from(image, 'base64'));
    const measure = require('./aha-hair-gap.cjs')(fs.readFileSync(path.join(__dirname, '../public/vtuber/studio/aha/aha.glb')));
    const gaps = checks.map(({yaw,mode,palette,pixels}) => ({yaw,mode,...measure(palette,Buffer.from(pixels,'base64'))}));
    console.log(metrics, gaps);
    for (const gap of gaps) {
      assert.ok(gap.middle >= 45 && gap.tip >= 40 && gap.split >= 12, `Missing coverage: ${JSON.stringify(gap)}`);
      assert.ok(gap.longest < 10, `Detached front lock: ${JSON.stringify(gap)}`);
    }
    assert.deepEqual(errors, []);
    assert.ok(metrics.turn > 100 && metrics.tilt > 100 && metrics.reset === 0);
    if (!process.env.HAIR_SKIP_BENCH) assert.ok(metrics.fps.length === 5 && Math.min(...metrics.fps) >= 30);
    if (process.env.HAIR_ILLUSTRATIONS) {
      const dir = process.env.HAIR_ILLUSTRATIONS;
      fs.mkdirSync(dir, {recursive: true});
      fs.writeFileSync(path.join(dir, 'aha-front.webp'), Buffer.from(frontPreview, 'base64'));
      fs.writeFileSync(path.join(dir, 'aha-rear.webp'), Buffer.from(rearPreview, 'base64'));
    }
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
