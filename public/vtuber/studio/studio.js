const el = id => document.getElementById(id);
const canvas = document.querySelector('canvas');
const report = message => { el('state').textContent = message; };
const inputs = new Map();
const expressions = {
  turn: { yaw: 25 }, gaze: { gazeX: 1 }, wink: { blinkL: 1 }, blink: { blinkL: 1, blinkR: 1 },
  brow: { browL: 1, browR: 1 }, smile: { smile: 1 }, open: { open: 1 },
};
let renderer, stopped = false, animation, live = false, ready = false;
let frames = 0, start = performance.now(), mounted = false;

async function attach(name) {
  const status = text => { el(`${name}-status`).textContent = text; };
  try {
    const { mount } = await import(`./${name}/${name}.js`);
    if (!stopped) inputs.set(name, mount(el(name), canvas, status));
  } catch (error) { status(`${name} unavailable: ${error}`); }
}
function sample(name, now) {
  const input = inputs.get(name);
  try { return input?.sample(now) ?? {}; }
  catch (error) {
    el(`${name}-status`).textContent = `${name} stopped: ${error}`;
    inputs.delete(name);
    input.destroy();
    return {};
  }
}
function draw() {
  if (stopped) return;
  const now = performance.now();
  const face = sample('tracking', now);
  const speech = sample('media', now);
  try {
    if (renderer?.frame(now, expressions[el('pose').value] ?? face, speech, el('zoom').valueAsNumber)) {
      frames++;
      // Never start device capture without a working avatar preview.
      if (!mounted) {
        mounted = true;
        start = now;
        attach('media');
        attach('tracking');
      }
    }
  } catch (error) {
    shutdown();
    report(`Render failed: ${error}. Reload to try again.`);
    return;
  }
  if (now - start >= 1000) {
    el('rate').textContent = `720p · ${Math.round(frames * 1000 / (now - start))} fps`;
    frames = 0; start = now;
  }
  animation = requestAnimationFrame(draw);
}
function select(useLive) {
  live = useLive;
  renderer.select(live);
  el('aha').setAttribute('aria-pressed', String(!live));
  el('live').setAttribute('aria-pressed', String(live));
  report(live ? 'Ayagami · Local model' : ready ? 'Aha · 3D' : 'Loading Aha...');
}
async function init() {
  const { default: initWasm, Studio } = await import('./renderer.js');
  await initWasm();
  const studio = await Studio.create(canvas);
  if (stopped) { studio.free(); return; }
  renderer = studio;
  el('aha').disabled = true;
  el('archive').disabled = false;
  el('archive').onchange = async event => {
    const input = event.target;
    const file = input.files[0];
    if (!file) return;
    input.disabled = true;
    try {
      if (file.size > 128 * 1024 ** 2) throw new Error('ZIP exceeds 128 MiB');
      report('Opening local model...');
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (stopped) return;
      renderer.load_live(bytes);
      el('live').disabled = false;
      select(true);
    } catch (error) { report(`Cannot open ZIP: ${error}`); }
    finally { input.value = ''; input.disabled = stopped; }
  };
  el('aha').onclick = () => select(false);
  el('live').onclick = () => select(true);
  report('Loading Aha...');
  const response = await fetch('./aha/aha.glb');
  if (!response.ok) throw new Error(`Aha: HTTP ${response.status}`);
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (stopped) return;
  renderer.load_aha(bytes);
  ready = true;
  el('aha').disabled = false;
  if (!live) select(false);
}
function shutdown() {
  if (stopped) return;
  stopped = true;
  cancelAnimationFrame(animation);
  for (const id of ['archive', 'aha', 'live']) el(id).disabled = true;
  for (const input of inputs.values()) input.destroy();
  inputs.clear();
  renderer?.free();
}
window.addEventListener('pagehide', shutdown, { once: true });
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
draw();
init().catch(error => {
  if (!stopped && !live) report(`Preview unavailable: ${error}`);
});
