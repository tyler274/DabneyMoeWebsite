// Debug-only replacement boot module. Exercise the same mounted Leptos panel,
// Tauri IPC and native publisher, with a synthetic program and oscillator.
const trace = key => window.__TAURI__.core.invoke('studio_probe', { key });
window.addEventListener('error', event => trace(event.message));
window.addEventListener('unhandledrejection', event => trace(String(event.reason)));
await trace('fixture loaded');
let stage = 'loading WASM';
const timeout = setTimeout(() => log({ error: `Stalled while ${stage}` }), 18000);

const tick = ms => new Promise(resolve => setTimeout(resolve, ms));
const log = result => window.__TAURI__.core.invoke('studio_probe', { result });
const root = document.body.appendChild(document.createElement('div'));
const canvas = document.createElement('canvas');
canvas.width = 1280; canvas.height = 720;
const ctx = canvas.getContext('2d');
let i = 0;
const timer = setInterval(() => {
  ctx.fillStyle = `rgb(${++i % 256},222,99)`;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
}, 33);
let audio, controls, stream, selected;
const messages = [];
try {
  const { default: init } = await import('./renderer.js');
  const { mountDesktop } = await import('./desktop.js');
  await init();
  stage = 'creating oscillator';
  await trace(stage);
  audio = new AudioContext({ sampleRate: 48000 });
  const tone = audio.createOscillator(), gain = audio.createGain();
  gain.gain.value = 0.5;
  const sink = audio.createMediaStreamDestination();
  tone.connect(gain); gain.connect(sink); tone.start();
  stage = 'resuming Web Audio';
  await trace(stage);
  await audio.resume();
  stage = 'mounting desktop panel';
  await trace(stage);
  selected = stream = sink.stream;
  controls = await mountDesktop(root, { canvas, getAudioStream: () => selected, report: text => messages.push(text) });
  await tick(100);
  const mic = root.querySelector('#studio-mic');
  if (mic.disabled) throw Error('Synthetic route not selected');
  mic.click();
  await tick(20);
  root.querySelector('#studio-start').click();
  const status = () => root.querySelector('#studio-output-status').textContent;
  for (let j = 0; j < 50 && !status().startsWith('Live:'); j++) await tick(100);
  if (!status().includes('Dabney VTuber Mic')) throw Error(status());
  messages.push(status());
  await tick(4300);
  selected = null;
  document.dispatchEvent(new Event('studio-audio-change'));
  await tick(250);
  messages.push(status());
  await log({ messages, sourceRetained: stream.getTracks()[0].readyState === 'live' });
} catch (error) {
  await log({ error: String(error), messages });
} finally {
  clearTimeout(timeout);
  controls?.destroy();
  clearInterval(timer);
  stream?.getTracks().forEach(t => t.stop());
  await audio?.close();
}
