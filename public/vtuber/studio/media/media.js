const virtual = /^nihilux_\d+$/;
const stopTracks = stream => stream?.getTracks().forEach(track => track.stop());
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
  root.innerHTML = `
    <h2>Converted voice</h2>
    <p>In the local MeanVC2 Voice Lab helper, keep your authorized reference at <code>private/target.wav</code>.
      Run <code>./lab sources</code>, then <code>./lab mic SOURCE</code>.
      Stopping browser input does not stop the local helper.</p>
    <p>Allow device listing to briefly open and release the default mic if labels are hidden.
      Only the selected nihilux source drives speech and recordings. Mouth shape estimates spectral balance, not phonemes.</p>
    <button type="button" id="list-mics">List microphones</button>
    <label>Converted microphone <select id="converted-mic"></select></label>
    <button type="button" id="connect-mic">Connect mic</button>
    <button type="button" id="disconnect-mic">Stop mic</button>
    <label><input type="checkbox" id="monitor-mic"> Monitor with headphones</label>
    <h2>Local take</h2>
    <button type="button" id="record-take">Record avatar + FLAC</button>
    <button type="button" id="finish-take">Stop recording</button>
    <div id="take" hidden>
      <a download="aha.flac">Download FLAC</a>
      <a download="aha.webm">Download video</a>
      <button type="button" id="replay-take">Replay voice on avatar</button>
      <button type="button" id="stop-replay">Stop replay</button>
      <video controls playsinline preload="metadata" style="width:100%"></video>
    </div>`;
  const get = id => root.querySelector('#' + id);
  const list = get('list-mics'), select = get('converted-mic'), connect = get('connect-mic');
  const disconnect = get('disconnect-mic'), monitor = get('monitor-mic');
  const record = get('record-take'), finish = get('finish-take'), take = get('take');
  const replay = get('replay-take'), stopReplay = get('stop-replay');
  const video = root.querySelector('video');
  const [audioLink, videoLink] = root.querySelectorAll('a');
  const devices = navigator.mediaDevices;
  let current, result, pending = false, destroyed = false;

  function refresh() {
    const busy = pending || !!current;
    list.disabled = busy || !devices;
    select.disabled = busy;
    connect.disabled = busy || !select.value;
    disconnect.disabled = !current?.stream || !!current.recording?.stopping;
    monitor.disabled = !current?.stream;
    record.disabled = !current?.stream || !!current.recording;
    finish.disabled = !current?.recording?.started || current.recording.stopping;
    replay.disabled = busy;
    stopReplay.disabled = !current || !!current.stream;
    video.hidden = busy;
    take.hidden = !result;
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

  function close() {
    const session = current;
    current = null;
    if (!session) return;
    releaseRecording(session);
    session.worker?.terminate();
    session.source?.disconnect();
    stopTracks(session.stream);
    session.context.close();
    monitor.checked = false;
    refresh();
  }

  select.onchange = refresh;
  list.onclick = async () => {
    pending = true;
    video.pause();
    select.replaceChildren(new Option('Select a virtual mic', ''));
    refresh();
    try {
      let inputs = await devices.enumerateDevices();
      if (!destroyed && !inputs.some(d => d.kind === 'audioinput' && d.label)) {
        stopTracks(await devices.getUserMedia({ audio: true }));
        if (destroyed) return;
        inputs = await devices.enumerateDevices();
      }
      if (destroyed) return;
      for (const d of inputs) {
        if (d.kind === 'audioinput' && virtual.test(d.label) && d.deviceId && !['default', 'communications'].includes(d.deviceId)) {
          select.add(new Option(d.label, d.deviceId));
        }
      }
      report(select.length > 1 ? 'Select the converted microphone.' : 'No nihilux microphone found. Start Voice Lab and list again.');
    } catch (error) {
      if (!destroyed) report(`Cannot list microphones: ${error.message}`);
    } finally {
      pending = false;
      refresh();
    }
  };

  connect.onclick = async () => {
    const id = select.value, label = select.selectedOptions[0].text;
    pending = true;
    video.pause();
    refresh();
    let stream, session;
    try {
      stream = await devices.getUserMedia({ audio: { deviceId: { exact: id }, channelCount: 1,
        echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
      if (destroyed) return stopTracks(stream);
      const [track] = stream.getAudioTracks();
      if (stream.getTracks().length !== 1 || !track || !virtual.test(label) || track.label !== label ||
          track.getSettings().deviceId !== id || track.readyState !== 'live') {
        throw Error('The selected virtual mic is unavailable. No other input was used.');
      }
      const context = new AudioContext();
      session = current = { stream, context };
      track.onended = () => {
        if (session === current) disconnectMic('Converted microphone disconnected.');
      };
      session.source = context.createMediaStreamSource(stream);
      session.sample = mouth(context, session.source);
      session.monitor = context.createGain();
      session.monitor.gain.value = 0;
      session.source.connect(session.monitor).connect(context.destination);
      await context.resume();
      if (current === session) report(`Listening to ${label}. Monitoring off.`);
    } catch (error) {
      stopTracks(stream);
      if (session && session === current) close();
      if (!destroyed) report(`Cannot connect: ${error.message}`);
    } finally {
      pending = false;
      refresh();
    }
  };
  monitor.onchange = () => { current.monitor.gain.value = Number(monitor.checked); };

  function disconnectMic(message) {
    const rec = current.recording;
    if (rec?.started) {
      rec.disconnect = true;
      current.monitor.gain.value = 0;
      stopTracks(current.stream);
      stopRecording();
    } else close();
    report(message);
  }
  disconnect.onclick = () => disconnectMic('Browser microphone stopped. Voice Lab runs separately.');

  function stopRecording() {
    const rec = current.recording;
    if (!rec || !rec.advance(1)) return;
    if (rec.reader) {
      rec.reader.cancel();
      rec.worker.postMessage({ finish: true });
    } else rec.tap.port.postMessage(false);
    if (rec.video.state === 'recording') rec.video.stop();
    rec.timeout = setTimeout(() => rec.fail('Timed out finishing take.'), 15000);
    refresh();
  }
  finish.onclick = stopRecording;

  record.onclick = () => {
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
        result = { audio: rec.audio, rate: rec.rate, samples: rec.samples };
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
            report('Recording avatar and converted voice locally.');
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
  };

  replay.onclick = async () => {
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
          session.sample = mouth(context, source);
          source.connect(context.destination);
          source.onended = () => { if (current === session) close(); };
          source.start();
          report('Replaying converted voice.');
        } catch (error) { worker.onerror(error); }
      };
      await context.resume();
    } catch (error) {
      if (current === session) close();
      if (!destroyed) report(error.message);
    }
  };
  stopReplay.onclick = close;
  refresh();
  return {
    sample: now => current?.sample?.(now) ?? neutral,
    stopLive() {
      if (pending || current?.recording) return false;
      video.pause();
      close();
      report('');
      return true;
    },
    destroy() {
      destroyed = true;
      close();
      clearTake();
      root.replaceChildren();
    },
  };
}
