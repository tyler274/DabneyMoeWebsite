const byId = id => document.getElementById(id);
const inputs = byId('inputs'), model = byId('model'), sentence = byId('prompt');
const cancel = byId('cancel'), audio = byId('audio');
const statusText = text => { byId('status').textContent = text; };
const [RESET, PROBE, READY, RUN, AUDIO, PLAYABLE, CANCEL, FAILURE] = [0, 1, 2, 3, 4, 5, 6, 7];
let state = 0, step, controller, current = null, url;

function transition(event, owner) {
  const next = step(state, event, owner === current);
  if (next === state) return false;
  state = next;
  inputs.disabled = state !== 2 && state !== 6;
  cancel.disabled = state < 3 || state > 5;
  return true;
}

function stop() {
  const previous = current;
  current = null;
  clearTimeout(previous?.timer);
  previous?.worker?.terminate();
}

function discard() {
  audio.oncanplay = audio.onerror = null;
  audio.pause();
  audio.hidden = true;
  audio.removeAttribute('src');
  audio.load();
  if (url) URL.revokeObjectURL(url);
  url = null;
}

function reset() {
  if (step) transition(RESET, current);
  stop();
  discard();
  sentence.value = model.value = '';
  statusText('Cleared.');
}

function fail(owner, message) {
  if (current !== owner) return;
  if (step) transition(FAILURE, owner);
  stop();
  discard();
  statusText(message + ' Recorded comparisons remain available.');
}

async function playback(data, owner) {
  const decoded = await new OfflineAudioContext(1, 1, 24000).decodeAudioData(data.audio.buffer.slice(0));
  if (current !== owner) return;
  const samples = decoded.getChannelData(0);
  const rms = Math.sqrt(samples.reduce((sum, n) => sum + n * n, 0) / samples.length);
  if (!(rms >= 0.001 && decoded.duration >= 0.25)) throw Error('Silent output');
  url = URL.createObjectURL(new Blob([data.audio], {type: 'audio/wav'}));
  audio.oncanplay = () => {
    if (!transition(PLAYABLE, owner)) return;
    audio.hidden = false;
    const seconds = (performance.now() - owner.started) / 1000;
    const rtf = data.wall / (decoded.duration * 1000);
    statusText(`Browser Q8_0: ${seconds.toFixed(2)} s from click to playable including checks and startup. ` +
      `Generation: ${(data.wall / 1000).toFixed(2)} s, ${rtf.toFixed(2)} RTF. Not a CUDA measurement. Use the player to listen or replay.`);
    audio.oncanplay = audio.onerror = null;
    stop();
  };
  audio.onerror = () => fail(owner, 'Playback failed.');
  audio.src = url;
}

async function start(request) {
  if (current || (request && state !== 2 && state !== 6)) return;
  const owner = current = {started: performance.now()};
  owner.timer = setTimeout(() => fail(owner, 'Local generation timed out.'), request ? 180000 : 20000);
  statusText('Checking this device...');
  try {
    if (!step) {
      const {instance, module} = await WebAssembly.instantiateStreaming(fetch('controller.wasm'));
      if (current !== owner) return;
      controller = module;
      step = instance.exports.generation_step;
    }
    if (!transition(request ? RUN : PROBE, owner)) return stop();
    discard();
    const worker = owner.worker = new Worker('worker.js');
    worker.onerror = event => {
      event.preventDefault();
      fail(owner, 'Worker failed.');
    };
    worker.onmessageerror = () => fail(owner, 'Worker message failed.');
    worker.onmessage = ({data}) => {
      if (current !== owner) return;
      if (data?.ready && transition(READY, owner)) {
        if (request) {
          try { worker.postMessage({...request, controller}); }
          catch { fail(owner, 'Could not send the file to the local worker.'); }
        } else {
          stop();
          statusText('Device checks passed. Select a file and enter a sentence.');
        }
      } else if (data?.error) {
        fail(owner, data.error);
      } else if (data?.audio && transition(AUDIO, owner)) {
        statusText('Checking audio...');
        playback(data, owner).catch(() => fail(owner, 'No playable speech.'));
      } else if (state === 4 && data?.message) {
        statusText(data.message);
      }
    };
  } catch {
    fail(owner, 'Local runtime unavailable.');
  }
}

byId('run').onclick = () => start({file: model.files[0], text: sentence.value.trim()});
cancel.onclick = () => {
  if (!step || !transition(CANCEL, current)) return;
  stop();
  discard();
  statusText('Cancelled.');
};
byId('clear').onclick = () => { reset(); start(); };
window.addEventListener('pagehide', reset);
window.addEventListener('pageshow', () => start());
if (document.readyState !== 'loading') start();
