import { AudioPhase, mount_audio } from '../renderer.js';

const stopTracks = stream => stream?.getTracks().forEach(track => track.stop());
const audioChanged = () => document.dispatchEvent(new Event('studio-audio-change'));
const neutral = { active: false, open: 0, form: 0 };

export function mouth(context, source) {
  const analyser = context.createAnalyser();
  analyser.fftSize = 1024;
  analyser.smoothingTimeConstant = 0;
  source.connect(analyser);
  const wave = new Float32Array(analyser.fftSize);
  const spectrum = new Float32Array(analyser.frequencyBinCount);
  const hz = context.sampleRate / analyser.fftSize;
  let open = 0, form = 0, last = 0;
  return now => {
    analyser.getFloatTimeDomainData(wave);
    let energy = 0;
    for (const x of wave) energy += x * x;
    const rms = Math.sqrt(energy / wave.length);
    // Compress quiet consonants and the initial attack of converted speech
    // without opening the jaw on a silent virtual channel.
    const target = Math.sqrt(Math.min(1, Math.max(0, (rms - 0.008) * 10)));
    let shape = 0;
    if (target) {
      analyser.getFloatFrequencyData(spectrum);
      let low = 0, high = 0;
      for (let i = Math.ceil(200 / hz); i * hz < 3500 && i < spectrum.length; i++) {
        const power = 10 ** (spectrum[i] / 10);
        if (i * hz < 900) low += power;
        else high += power;
      }
      shape = (high - low) / (high + low + 1e-10);
    }
    const dt = Math.max(0, now - last);
    last = now;
    open += (target - open) * (1 - Math.exp(-dt / (target > open ? 15 : 60)));
    form += (shape - form) * (1 - Math.exp(-dt / 45));
    return open < 0.01 ? neutral : { active: true, open, form };
  };
}

// Ready, recording, finishing, released. The verifier checks this exact
// decision tree with integer events: started, stop, publish, abort.
function recordingStep(state, event, current) {
  if (!current) return state;
  if (event === 3) return 3;
  if (state === 0 && event === 0) return 1;
  if (state === 1 && event === 1) return 2;
  if (state === 2 && event === 2) return 3;
  return state;
}

export function videoType() {
  return ['video/webm;codecs=vp9,opus', 'video/webm;codecs=vp8,opus', 'video/mp4;codecs=avc1.42E01E,mp4a.40.2']
    .find(type => globalThis.MediaRecorder?.isTypeSupported(type));
}

function codec() {
  return new Worker(new URL('./flac-worker.js', import.meta.url));
}

export function mount(root, canvas, report) {
  const devices = navigator.mediaDevices;
  const actions = {
    route: () => { resetDevices(); report('List microphones to choose an input.'); },
    list: () => listDevices(false), allow: () => listDevices(true), connect,
    disconnect: () => disconnectMic('Browser microphone stopped. Voice Lab runs separately.'),
    monitor: () => { if (getAudioStream()) current.monitor.gain.value = Number(monitor.checked); },
    record, finish: stopRecording, replay, stop: close,
  };
  const controls = mount_audio(root, name => { if (!destroyed) actions[name](); }, !!devices);
  const get = id => root.querySelector('#' + id);
  const select = get('converted-mic'), monitor = get('monitor-mic');
  const allow = get('allow-labels'), level = get('input-level');
  const video = root.querySelector('video');
  const [audioLink, videoLink] = root.querySelectorAll('a');
  let current, result, pending = false, destroyed = false;
  const getAudioStream = () => current?.connected && current.track.readyState === 'live' ? current.stream : null;

  function refresh() {
    if (destroyed) return;
    const rec = current?.recording;
    const phase = rec ? rec.stopping ? AudioPhase.Finishing : rec.started ? AudioPhase.Recording : AudioPhase.Starting
      : current && !current.stream ? AudioPhase.Replay : pending ? AudioPhase.Pending
      : getAudioStream() ? AudioPhase.Live : AudioPhase.Idle;
    controls.update(phase, !!result, !!select.value);
    root.dataset.recording = String(Boolean(rec?.started));
  }

  function clearTake() {
    video.pause();
    video.removeAttribute('src');
    video.load();
    for (const link of [audioLink, videoLink]) {
      if (link.hasAttribute('href')) URL.revokeObjectURL(link.href);
      link.removeAttribute('href');
    }
    result = null;
  }

  function releaseRecording(session) {
    const rec = session.recording;
    if (!rec) return;
    const stopping = rec.stopping || rec.state === 3;
    rec.state = recordingStep(rec.state, 3, true);
    session.recording = null;
    clearTimeout(rec.timeout);
    if (rec.video?.state === 'recording') rec.video.stop();
    stopTracks(rec.canvasStream);
    if (rec.destination) {
      session.source.disconnect(rec.destination);
      stopTracks(rec.destination.stream);
      if (!stopping) rec.reader?.cancel();
    }
    rec.worker.terminate();
    if (rec.tap) {
      session.source.disconnect(rec.tap);
      if (!stopping) rec.tap.port.postMessage(false);
      rec.tap.port.close();
      rec.tap.disconnect();
    }
  }

  function releaseMic(session) {
    if (session.track) session.track.onended = null;
    stopTracks(session.stream);
    monitor.checked = false;
    if (session.connected) {
      session.connected = false;
      audioChanged();
    }
  }

  function close() {
    const session = current;
    current = null;
    if (!session) return;
    releaseRecording(session);
    session.worker?.terminate();
    session.source?.disconnect();
    controls.silence();
    releaseMic(session);
    session.context.close();
    level.value = 0;
    refresh();
  }

  function resetDevices() {
    select.replaceChildren(new Option(controls.is_call() ? 'Select a microphone' : 'Select a virtual mic', ''));
    allow.hidden = true;
  }
  resetDevices();
  async function listDevices(reveal) {
    if (pending || current || destroyed) return;
    pending = true;
    video.pause();
    resetDevices();
    refresh();
    try {
      // A separate, explicit permission probe never feeds the session graph.
      if (reveal) stopTracks(await devices.getUserMedia({ audio: true }));
      if (destroyed) return;
      const inputs = await devices.enumerateDevices();
      if (destroyed) return;
      if (!inputs.some(d => d.kind === 'audioinput' && d.label)) {
        allow.hidden = false;
        return report('Device names are hidden. Allow access to list microphones.');
      }
      for (const d of inputs) {
        if (d.kind === 'audioinput' && controls.permits(d.deviceId, d.label)) {
          select.add(new Option(d.label, d.deviceId));
        }
      }
      report(select.length > 1 ? 'Select a microphone.' : controls.is_call() ? 'No call microphone found.'
        : 'No nihilux microphone found. Start Voice Lab and list again.');
    } catch (error) {
      if (!destroyed) report(`Cannot list microphones: ${error.message}`);
    } finally {
      pending = false;
      refresh();
    }
  }

  async function connect() {
    const id = select.value, label = select.selectedOptions[0]?.text;
    if (destroyed || pending || current || !controls.permits(id, label ?? '')) return;
    pending = true;
    monitor.checked = false;
    video.pause();
    refresh();
    let stream, session;
    try {
      stream = await devices.getUserMedia({ audio: { deviceId: { exact: id }, channelCount: 1,
        echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
      if (destroyed) return stopTracks(stream);
      const [track] = stream.getAudioTracks();
      if (stream.getTracks().length !== 1 || !track || !controls.permits(id, label ?? '') || track.label !== label ||
          track.getSettings().deviceId !== id || track.readyState !== 'live') {
        throw Error('The selected mic is unavailable. No other input was used.');
      }
      const context = new AudioContext();
      session = current = { stream, track, context, call: controls.is_call() };
      track.onended = () => {
        if (session === current) disconnectMic('Microphone disconnected.');
      };
      session.source = context.createMediaStreamSource(stream);
      controls.listen(session.source);
      session.monitor = context.createGain();
      session.monitor.gain.value = 0;
      session.source.connect(session.monitor).connect(context.destination);
      await context.resume();
      if (current === session) {
        if (track.readyState !== 'live') throw Error('Microphone disconnected.');
        session.connected = true;
        audioChanged();
        report(`Listening to ${label}. Monitoring off.`);
      }
    } catch (error) {
      stopTracks(stream);
      if (session && session === current) close();
      if (!destroyed) report(`Cannot connect: ${error.message}`);
    } finally {
      pending = false;
      refresh();
    }
  }

  function disconnectMic(message) {
    if (!current?.stream) return;
    const rec = current.recording;
    if (rec?.started) {
      rec.disconnect = true;
      current.monitor.gain.value = 0;
      releaseMic(current);
      stopRecording();
    } else close();
    report(message);
  }

  function stopRecording() {
    const rec = current?.recording;
    if (!rec || !rec.advance(1)) return;
    if (rec.reader) {
      rec.reader.cancel();
      rec.worker.postMessage({ finish: true });
    } else rec.tap.port.postMessage(false);
    if (rec.video.state === 'recording') rec.video.stop();
    rec.timeout = setTimeout(() => rec.fail('Timed out finishing take.'), 15000);
    refresh();
  }

  function record() {
    if (!getAudioStream() || current.recording || !controls.can_record()) return;
    const session = current;
    const { context, source } = session;
    try {
      const mimeType = ['video/webm;codecs=vp9,opus', 'video/webm;codecs=vp8,opus', 'video/mp4;codecs=avc1.42E01E,mp4a.40.2']
        .find(type => MediaRecorder.isTypeSupported(type));
      if (!mimeType || !canvas.captureStream || !context.audioWorklet) throw Error('This browser cannot record avatar takes.');
      const rec = session.recording = {
        worker: codec(), state: 0,
        get started() { return this.state === 1 || this.state === 2; },
        get stopping() { return this.state === 2; },
        advance(event) {
          const next = recordingStep(this.state, event, valid());
          if (next === this.state) return false;
          this.state = next;
          return true;
        },
      };
      const valid = () => current === session && session.recording === rec;
      refresh();
      rec.fail = message => {
        if (!valid()) return;
        releaseRecording(session);
        if (rec.disconnect) close();
        refresh();
        report(message);
      };
      rec.timeout = setTimeout(() => rec.fail('Cannot start the FLAC encoder.'), 15000);
      const parts = [];
      function publish() {
        if (!rec.audio || !rec.movie || !rec.advance(2)) return;
        if (!rec.movie.size) return rec.fail('No video frames recorded.');
        releaseRecording(session);
        close();
        clearTake();
        result = { audio: rec.audio, rate: rec.rate, samples: rec.samples, call: session.call };
        audioLink.href = URL.createObjectURL(rec.audio);
        videoLink.download = mimeType.startsWith('video/mp4') ? 'aha.mp4' : 'aha.webm';
        video.src = videoLink.href = URL.createObjectURL(rec.movie);
        refresh();
        report('Local take ready. Browser microphone stopped.');
      }
      rec.worker.onerror = e => rec.fail(e.message || 'FLAC encoder failed.');
      rec.worker.onmessage = async ({ data }) => {
        if (!valid()) return;
        try {
          if (data.ready && !window.MediaStreamTrackProcessor) {
            await context.audioWorklet.addModule(new URL('./capture.js', import.meta.url));
            if (valid()) rec.worker.postMessage({ rate: context.sampleRate });
            return;
          }
          if (data.ready || data.started) {
            if (!rec.advance(0)) return;
            clearTimeout(rec.timeout);
            // Keep one live mono track for both outputs even when a virtual
            // source temporarily stops producing packets during silence.
            rec.destination = context.createMediaStreamDestination();
            rec.destination.channelCount = 1;
            source.connect(rec.destination);
            const [track] = rec.destination.stream.getAudioTracks();
            if (data.ready) {
              rec.reader = new MediaStreamTrackProcessor({ track, maxBufferSize: 256 }).readable.getReader();
            } else {
              rec.tap = new AudioWorkletNode(context, 'take-capture', { numberOfOutputs: 0, channelCount: 1, channelCountMode: 'explicit' });
              rec.tap.onprocessorerror = () => rec.fail('Audio capture failed.');
              rec.tap.port.onmessage = ({ data }) => {
                if (valid()) rec.worker.postMessage(data, data.pcm ? [data.pcm.buffer] : []);
              };
              source.connect(rec.tap);
            }
            rec.canvasStream = canvas.captureStream(30);
            const combined = new MediaStream([...rec.canvasStream.getVideoTracks(), track]);
            rec.video = new MediaRecorder(combined, { mimeType });
            rec.video.ondataavailable = e => parts.push(e.data);
            rec.video.onerror = () => rec.fail('Video recording failed.');
            rec.video.onstop = () => {
              if (!valid()) return;
              if (!rec.stopping) stopRecording();
              rec.movie = new Blob(parts, { type: mimeType });
              publish();
            };
            rec.video.start(1000);
            rec.tap?.port.postMessage(true);
            refresh();
            report(session.call ? 'Recording unconverted Call Audio locally.' : 'Recording avatar and converted voice locally.');
            while (rec.reader && valid() && !rec.stopping) {
              const { done, value: frame } = await rec.reader.read();
              if (done) break;
              if (valid() && !rec.stopping) rec.worker.postMessage({ frame }, [frame]);
              else frame.close();
            }
          }
          if (data.audio && rec.stopping) {
            rec.audio = data.audio;
            rec.rate = data.rate;
            rec.samples = data.samples;
            publish();
          }
        } catch (error) { rec.fail(error.message); }
      };
    } catch (error) {
      if (current !== session) return;
      releaseRecording(session);
      refresh();
      report(error.message);
    }
  }

  async function replay() {
    if (pending || current || !result) return;
    video.pause();
    let session;
    try {
      const context = new AudioContext();
      session = current = { context };
      refresh();
      const worker = session.worker = codec();
      worker.onerror = e => {
        if (current !== session) return;
        close();
        report(e.message || 'FLAC replay failed.');
      };
      const bytes = result.audio.arrayBuffer();
      worker.onmessage = async ({ data }) => {
        if (current !== session) return;
        try {
          if (data.ready) {
            const buffer = await bytes;
            if (current === session) worker.postMessage({ bytes: new Uint8Array(buffer), samples: result.samples }, [buffer]);
            return;
          }
          worker.terminate();
          const source = session.source = context.createBufferSource();
          source.buffer = context.createBuffer(1, data.output.length, result.rate);
          source.buffer.copyToChannel(data.output, 0);
          controls.listen(source);
          source.connect(context.destination);
          source.onended = () => { if (current === session) close(); };
          source.start();
          report(result.call ? 'Replaying unconverted Call Audio.' : 'Replaying converted voice.');
        } catch (error) { worker.onerror(error); }
      };
      await context.resume();
    } catch (error) {
      if (current === session) close();
      if (!destroyed) report(error.message);
    }
  }
  refresh();
  return {
    getAudioStream,
    sample(now) {
      const pose = current && !destroyed ? controls.sample(now) ?? neutral : neutral;
      if (level.value !== pose.open) level.value = pose.open;
      return pose;
    },
    stopLive() {
      if (pending || current?.recording) return false;
      video.pause();
      close();
      report('');
      return true;
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      close();
      clearTake();
      controls.free();
    },
  };
}
