// Injected only in a debug `--studio --probe` window with WebKit mock devices.
// Measure APIs, not just property names. Never request a default input.
window.addEventListener('load', async () => {
  const data = { origin: location.href, secure: isSecureContext };
  const attempt = async (key, run, timeout = 10000) => {
    window.__TAURI__.core.invoke('studio_probe', {key});
    let timer;
    try {
      data[key] = await Promise.race([run(), new Promise((_, reject) => {
        timer = setTimeout(() => reject(Error('timed out')), timeout);
      })]);
    } catch (e) { data[key] = String(e); }
    finally { clearTimeout(timer); }
  };
  const frame = document.createElement('canvas');
  frame.width = 1280;
  frame.height = 720;
  const ctx = frame.getContext('2d');
  ctx.fillStyle = '#83a41f';
  ctx.fillRect(0, 0, 1280, 720);
  await attempt('webgl2', async () => {
    const gl = document.createElement('canvas').getContext('webgl2');
    gl.clearColor(1, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    const pixel = new Uint8Array(4);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
    return pixel[0] === 255;
  });
  await attempt('ipc', () => window.__TAURI__.core.invoke('studio_probe', ctx.getImageData(0, 0, 1280, 720).data.buffer));
  await attempt('camera', async () => {
    const choices = (await navigator.mediaDevices.enumerateDevices()).filter(d =>
      d.kind === 'videoinput' && d.deviceId && /mock/i.test(d.label));
    if (!choices.length) return 'no named mock camera exposed before permission';
    const id = choices[0].deviceId;
    const stream = await navigator.mediaDevices.getUserMedia({video: {deviceId: {exact: id}}, audio: false});
    try { return stream.getVideoTracks()[0]?.getSettings().deviceId === id; }
    finally { stream.getTracks().forEach(track => track.stop()); }
  });
  await attempt('audioWorklet', async () => {
    const audio = new AudioContext({sampleRate: 48000});
    try {
      await audio.audioWorklet.addModule('./media/capture.js');
      const node = new AudioWorkletNode(audio, 'take-capture');
      const oscillator = audio.createOscillator();
      oscillator.connect(node);
      const dest = audio.createMediaStreamDestination();
      node.connect(dest);
      node.port.postMessage(true);
      oscillator.start();
      await audio.resume();
      const peak = await new Promise(resolve => {
        node.port.onmessage = e => resolve(Math.max(...e.data.pcm));
      });
      return { rate: audio.sampleRate, peak };
    } finally { await audio.close(); }
  });
  await attempt('recording', async () => {
    const stream = frame.captureStream(30);
    const blobs = [];
    try {
      const recorder = new MediaRecorder(stream);
      const finished = new Promise((resolve, reject) => {
        recorder.ondataavailable = e => blobs.push(e.data);
        recorder.onstop = () => resolve(new Blob(blobs).size);
        recorder.onerror = e => reject(e.error);
      });
      recorder.start();
      for (let i = 0; i < 10; ++i) {
        ctx.clearRect(i * 20, 0, 20, 720);
        await new Promise(r => setTimeout(r, 50));
      }
      recorder.stop();
      return { bytes: await finished, mime: recorder.mimeType };
    } finally { stream.getTracks().forEach(track => track.stop()); }
  });
  const el = id => document.getElementById(id);
  const next = () => new Promise(resolve => requestAnimationFrame(resolve));
  const selected = id => el(id)?.getAttribute('aria-pressed') === 'true';
  const waitFor = async test => {
    const deadline = performance.now() + 20000;
    while (!test()) {
      const state = el('state')?.textContent || el('boot')?.textContent;
      if (performance.now() > deadline || /failed|unavailable|Cannot open ZIP/i.test(state)) {
        throw Error(`${state}: ${el('output-status')?.value}`);
      }
      await next();
    }
  };
  const change = (id, value) => {
    const input = el(id);
    input.value = value;
    if (input.value !== value) throw Error(`Missing ${id} option`);
    input.dispatchEvent(new Event('change', {bubbles: true}));
  };
  // Read the composited program, not a second renderer or the backdrop.
  const capture = async (pose = '') => {
    change('pose', pose);
    await next();
    await next();
    return el('program').getContext('2d').getImageData(0, 0, 1280, 720).data;
  };
  function ink(pixels) {
    let count = 0;
    for (let i = 3; i < pixels.length; i += 4) if (pixels[i] > 32) count++;
    return count;
  }
  function diff(a, b) {
    let count = 0, minX = 1280, maxX = -1;
    for (let i = 0; i < a.length; i += 4) {
      if (Math.max(Math.abs(a[i] - b[i]), Math.abs(a[i+1] - b[i+1]),
                   Math.abs(a[i+2] - b[i+2]), Math.abs(a[i+3] - b[i+3])) <= 12) continue;
      const x = (i / 4) % 1280;
      count++;
      minX = Math.min(minX, x);
      maxX = Math.max(maxX, x);
    }
    return {count, minX, maxX};
  }
  let initial;
  await attempt('boot', async () => {
    await waitFor(() => selected('aha') && !el('aha').disabled &&
      el('desktop-tools')?.hidden === false && el('studio-start') && el('studio-sync'));
    change('background', 'transparent');
    initial = await capture();
    return {
      renderer: el('state').textContent, ink: ink(initial),
      broadcast: !!document.querySelector('#desktop-tools #studio-start:enabled') &&
        el('studio-stop').disabled && el('studio-camera').value === 'pipewire' && !el('studio-mic').checked,
      sync: document.querySelector('#desktop-tools #studio-sync button:enabled')?.textContent === 'Choose clone',
    };
  }, 25000);
  if (initial) await attempt('model', async () => {
    if (!modelKind) return null;
    const bytes = modelKind === 'glb' ? await (await fetch('./aha/aha.glb')).arrayBuffer()
      : await window.__TAURI__.core.invoke('studio_probe', {privateModel: true});
    const transfer = new DataTransfer();
    transfer.items.add(new File([bytes], `private.${modelKind}`));
    const rigged = modelKind !== 'zip';
    const archive = el(rigged ? 'avatar-file' : 'archive');
    archive.files = transfer.files;
    archive.dispatchEvent(new Event('change', {bubbles: true}));
    await waitFor(() => !selected('aha') && !archive.disabled && (rigged
      ? document.querySelector('.avatars button[aria-pressed="true"]') : selected('live')));
    if (modelKind === 'glb') {
      const head = [...document.querySelectorAll('.avatar-controls select')]
        .find(s => s.parentElement.firstChild.textContent === 'head');
      head.value = [...head.options].find(o => o.textContent.includes(': Head_M (')).value;
      head.dispatchEvent(new Event('change', {bubbles: true}));
    }
    const neutral = await capture();
    const changes = rigged ? {turn: diff(neutral, await capture('turn'))} : {
      left: diff(neutral, await capture('wink')),
      right: diff(neutral, await capture('winkRight')),
    };
    change('pose', '');
    el('aha').click();
    await waitFor(() => selected('aha') && !selected('live'));
    const restored = await capture();
    return {
      bytes: bytes.byteLength, ink: ink(neutral), from3D: diff(initial, neutral).count,
      ...changes,
      restored: el('state').textContent, restoredInk: ink(restored), fromModel: diff(neutral, restored).count,
    };
  }, 30000);
  await window.__TAURI__.core.invoke('studio_probe', {result: data});
}, { once: true });
