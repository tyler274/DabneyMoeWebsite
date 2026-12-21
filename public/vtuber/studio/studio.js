// Browser adapters for the WASM studio, external input workers and Tauri.
const el = id => document.getElementById(id);
const report = message => { (el('state') ?? el('boot')).textContent = message; };
const inputs = new Map();
let desk, canvas, renderer, avatars, desktop, bard, bardPending;
let stopped = false;
const performing = () => el('mode')?.value === 'bard';
const silent = { face: {}, speech: { active: false, open: 0, form: 0 } };

let currentBardFrame = null;
let lastBardTime = -1;
function getBardFrame(now) {
  if (!bard) return silent;
  if (lastBardTime !== now) {
    currentBardFrame = bard.sample(now);
    lastBardTime = now;
  }
  return currentBardFrame;
}

async function ensureBard() {
  if (bard || bardPending || !canvas || stopped) return bard;
  bardPending = true;
  try {
    let show = el('show');
    if (!show) {
      show = document.createElement('canvas');
      show.id = 'show';
      show.width = 1280;
      show.height = 720;
      show.setAttribute('aria-label', 'Clean Bard scene');
      show.hidden = true;
      el('bard').prepend(show);
    }
    const { mountBard } = await import('./media/bard.js');
    if (stopped) return;
    bard = mountBard(el('bard'), canvas, show);
    return bard;
  } catch (error) {
    if (!stopped) el('mode-status').textContent = `Bard mode unavailable: ${error}`;
  } finally {
    bardPending = false;
  }
}

if (el('mode')) {
  el('mode').onchange = () => {
    if (performing() && inputs.get('media')?.stopLive() === false) {
      el('mode').value = 'live';
      el('mode-status').textContent = 'Finish your take or device request before switching to Bard mode.';
      return;
    }
    el('mode-status').textContent = '';
    el('bard').hidden = !performing();
    el('studio').hidden = performing();
    if (performing()) {
      inputs.get('tracking')?.destroy();
      inputs.delete('tracking');
      const status = el('tracking-status');
      if (status) status.textContent = '';
      ensureBard();
    } else {
      bard?.leave();
      if (canvas) attach('tracking');
    }
  };
}

async function attach(name) {
  const status = text => {
    if (stopped) return;
    const node = el(`${name}-status`);
    if (node) node.textContent = text;
  };
  try {
    const { mount } = await import(`./${name}/${name}.js`);
    if (!stopped && !inputs.has(name) && (name !== 'tracking' || !performing())) {
      const root = el(name);
      if (root) inputs.set(name, mount(root, canvas, status));
    }
  } catch (error) { status(`${name} unavailable: ${error}`); }
}
function sample(name, now) {
  if (performing()) {
    const frame = getBardFrame(now);
    if (name === 'tracking') return frame.face ?? {};
    if (name === 'media') return frame.speech ?? {};
    return {};
  }
  const input = inputs.get(name);
  try { return input?.sample(now) ?? {}; }
  catch (error) {
    const status = el(`${name}-status`);
    if (status) status.textContent = `${name} stopped: ${error}`;
    inputs.delete(name);
    input?.destroy();
    return {};
  }
}
async function attachDesktop() {
  if (!(window.__TAURI_INTERNALS__ || window.__TAURI__) || !/Linux/.test(navigator.userAgent) || /Android/.test(navigator.userAgent)) return;
  const root = el('desktop-tools');
  if (!root) return;
  try {
    const { mountDesktop } = await import('./desktop.js');
    if (stopped) return;
    desktop = await mountDesktop(root, {
      canvas, getAudioStream: () => inputs.get('media')?.getAudioStream() ?? null,
      getProject: () => desk.get_project(), loadProject: project => desk.load_project(project),
      report: message => { if (!stopped) { const out = el('output-status'); if (out) out.value = message; } },
    });
    if (stopped) desktop?.destroy();
    else root.hidden = false;
  } catch (error) {
    if (!stopped) { const out = el('output-status'); if (out) out.value = `Desktop output unavailable: ${error}`; }
  }
}
async function attachLibrary() {
  const root = el('avatar-tools');
  if (!root) return;
  try {
    const { mountAvatars } = await import('./avatars.js');
    if (stopped) return;
    avatars = await mountAvatars(root, renderer, report);
    if (stopped) return avatars?.destroy();
  } catch (error) {
    if (!stopped) { const status = el('project-status'); if (status) status.textContent = `Additional avatar tools unavailable: ${error}`; }
  }
  if (!stopped) await desk.hydrate().catch(error => { if (!stopped) report(`Cannot restore avatar: ${error}`); });
}
function attachInputs() {
  attach('media');
  attach('tracking');
  attachLibrary();
  attachDesktop();
}
function failed(error) {
  if (performing()) bard?.hideStage();
  shutdown();
  report(`Render failed: ${error}. Reload to try again.`);
}
function onAvatar({ detail: { id, kind } }) { desk.model_changed(id, kind); }
function select(live, bytes) {
  if (bytes) renderer.load_live(bytes);
  renderer.select(live);
  const detail = live ? { id: 'live', kind: 'cubism' } : { id: 'aha', kind: 'aha' };
  document.dispatchEvent(new CustomEvent('studio-avatar-change', { detail }));
  report(live ? 'Ayagami · Local model' : 'Aha · 3D');
}
async function init() {
  const { default: initWasm, Studio, mount_workspace } = await import('./renderer.js');
  await initWasm();
  if (stopped) return;
  desk = mount_workspace(el('studio'), {
    select, sample, attachInputs, failed,
    frame: (now, face, speech, zoom) => {
      const ok = renderer.frame(now, face, speech, zoom);
      if (ok && performing() && bard) bard.draw(getBardFrame(now));
      return ok;
    },
    manifests: bytes => renderer.live_models(bytes),
    loadCubism: ({ id, path }, bytes) => renderer.load_live_model(id, bytes, path),
    load3D: (key, bytes) => renderer.load_3d(`avatar-${key.slice(7, 71)}`, bytes, key.endsWith('.vrm')),
    getModelState: () => avatars?.getState(), restoreModel: state => avatars?.restore(state),
  });
  el('boot').hidden = true;
  canvas = el('program');
  const studio = await Studio.create(desk.avatar_surface());
  if (stopped) { studio.free(); return; }
  renderer = studio;
  renderer.set_transparent?.(true);
  report('Loading Aha...');
  let loaded = false;
  try {
    const response = await fetch('./aha/aha.glb');
    if (!response.ok) throw new Error(`Aha: HTTP ${response.status}`);
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (stopped) return;
    renderer.load_aha(bytes);
    // Do not replace the saved model selection when initializing the fallback.
    select(false);
    loaded = true;
  } catch (error) {
    if (stopped) return;
    report(`Preview unavailable: ${error}. Open a local Live2D ZIP to continue.`);
  }
  document.addEventListener('studio-avatar-change', onAvatar);
  if (performing()) ensureBard();
  desk.start(loaded);
}
function shutdown() {
  if (stopped) return;
  stopped = true;
  document.removeEventListener('studio-avatar-change', onAvatar);
  bard?.destroy();
  for (const input of inputs.values()) input.destroy();
  inputs.clear();
  desk?.save();
  desktop?.destroy();
  avatars?.destroy();
  renderer?.free();
  desk?.free();
  el('boot').hidden = false;
}
window.addEventListener('pagehide', shutdown, { once: true });
window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
init().catch(error => { if (!stopped) report(`Preview unavailable: ${error}`); });
