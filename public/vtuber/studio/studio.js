import { mountBard } from './media/bard.js';

const el = id => document.getElementById(id);
const canvas = document.querySelector('canvas');
const report = message => { el('state').textContent = message; };
const inputs = new Map();
const expressions = {
  turn: { yaw: 25 }, gaze: { gazeX: 1 }, wink: { blinkL: 1 }, winkRight: { blinkR: 1 }, blink: { blinkL: 1, blinkR: 1 },
  brow: { browL: 1, browR: 1 }, smile: { smile: 1 }, open: { open: 1 },
};
let renderer, stopped = false, animation, live = false, ready = false;
let frames = 0, start = performance.now();
const bard = mountBard(el('bard'), canvas, el('show'));
const performing = () => el('mode').value === 'bard';
if (window.__TAURI_INTERNALS__) {
  const back = document.querySelector('header a');
  back.href = '/';
  back.textContent = '← Back to Dabney';
}

el('mode').onchange = () => {
  if (performing() && inputs.get('media')?.stopLive() === false) {
    el('mode').value = 'live';
    el('mode-status').textContent = 'Finish your take or device request before switching to Bard mode.';
    return;
  }
  el('mode-status').textContent = '';
  el('bard').hidden = !performing();
  el('tracking-panel').hidden = el('media-panel').hidden = performing();
  el('live').hidden = el('archive').parentElement.hidden = el('pose').parentElement.hidden = performing();
  if (performing()) {
    inputs.get('tracking')?.destroy();
    inputs.delete('tracking');
    el('tracking-status').textContent = '';
    if (live) select(false);
  } else {
    bard.leave();
    attach('tracking');
  }
};

async function attach(name) {
  const status = text => { el(`${name}-status`).textContent = text; };
  try {
    const { mount } = await import(`./${name}/${name}.js`);
    if (!stopped && !inputs.has(name) && (name !== 'tracking' || !performing())) {
      inputs.set(name, mount(el(name), canvas, status));
    }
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
  try {
    const frame = performing() ? bard.sample(now) : {
      face: expressions[el('pose').value] ?? sample('tracking', now), speech: sample('media', now),
    };
    if (renderer?.frame(now, frame.face, frame.speech, el('zoom').valueAsNumber)) {
      if (performing()) bard.draw(frame);
      frames++;
    }
  } catch (error) {
    if (performing()) bard.hideStage();
    report(`Render failed: ${error}`);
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
      if (!performing()) select(true);
    } catch (error) { report(`Cannot open ZIP: ${error}`); }
    finally { input.value = ''; input.disabled = false; }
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
  if (!live) select(false);
}
window.addEventListener('pagehide', () => {
  stopped = true;
  cancelAnimationFrame(animation);
  bard.destroy();
  for (const input of inputs.values()) input.destroy();
  inputs.clear();
  renderer?.free();
}, { once: true });
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
attach('media');
attach('tracking');
draw();
init().catch(error => report(`Preview unavailable: ${error}`));
