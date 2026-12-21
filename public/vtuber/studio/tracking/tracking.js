import { neutral, timeline } from './pose.js';

// Mirrored pose: positive yaw/gazeX point right, pitch/gazeY up, roll clockwise.
// The host mixes speech into open and owns the avatar canvas exclusively.
export function mount(root, _canvas, report) {
  root.innerHTML = `
    <button type="button">Enable camera</button>
    <button type="button" disabled>Set neutral face</button>
    <label>Expression delay <input type="range" min="0" max="1000" step="10" value="0">
      <output>0 ms</output></label>
    <small>Camera stays on this device. Look straight ahead with a relaxed face to set neutral. Try 500 ms for converted voice.</small>`;
  const [toggle, calibrate] = root.querySelectorAll('button');
  const delay = root.querySelector('input');
  const label = root.querySelector('output');
  delay.oninput = () => { label.value = `${delay.value} ms`; };
  let active;

  function stop(message) {
    const session = active;
    if (!session) return;
    active = null;
    session.worker?.terminate();
    session.frames?.free();
    session.video.cancelVideoFrameCallback?.(session.callback);
    session.video.srcObject?.getTracks().forEach(track => track.stop());
    session.video.srcObject = null;
    toggle.textContent = 'Enable camera';
    calibrate.disabled = true;
    if (message) report(message);
  }

  async function start() {
    const video = document.createElement('video');
    video.muted = video.playsInline = true;
    const session = { video };
    active = session;
    toggle.textContent = 'Stop camera';
    report('Waiting for camera permission.');
    const fail = () => {
      if (active === session) stop('Face tracking failed. Check browser support and try again.');
    };
    try {
      if (!navigator.mediaDevices?.getUserMedia || !video.requestVideoFrameCallback) {
        stop('Camera tracking requires HTTPS or localhost and a modern browser.');
        return;
      }
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { width: { ideal: 640 }, height: { ideal: 480 }, facingMode: 'user' }, audio: false,
      });
      if (active !== session) {
        stream.getTracks().forEach(track => track.stop());
        return;
      }
      video.srcObject = stream;
      stream.getVideoTracks()[0].onended = () => {
        if (active === session) stop('Camera disconnected.');
      };
      report('Loading local face tracker.');
      await video.play();
      if (active !== session) return;
      session.frames = timeline();
      const worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
      session.worker = worker;
      worker.onerror = worker.onmessageerror = fail;
      let busy = false;
      let found;
      async function capture(time) {
        if (active !== session) return;
        session.callback = video.requestVideoFrameCallback(capture);
        if (busy) return;
        busy = true;
        try {
          const bitmap = await createImageBitmap(video);
          if (active !== session) bitmap.close();
          else worker.postMessage({ bitmap, time }, [bitmap]);
        } catch {
          fail();
        }
      }
      worker.onmessage = ({ data }) => {
        if (active !== session) return;
        if (data.ready) {
          session.callback = video.requestVideoFrameCallback(capture);
          return;
        }
        busy = false;
        session.frames.push(data.time, data.pose);
        // A body-only result must not enable face calibration.
        const faceVisible = Boolean(data.pose?.faceVisible);
        if (found !== faceVisible) {
          found = faceVisible;
          calibrate.disabled = !found;
          report(found ? 'Tracking face.' : 'Looking for a face.');
        }
      };
    } catch (error) {
      if (active !== session) return;
      if (error.name === 'NotAllowedError') stop('Camera access denied.');
      else if (!video.srcObject) stop('No camera available.');
      else fail();
    }
  }

  toggle.onclick = () => active ? stop('Camera off.') : start();
  calibrate.onclick = () => report(active?.frames?.calibrate(performance.now())
    ? 'Neutral face set.' : 'Face not found. Try again.');
  const leave = () => stop();
  window.addEventListener('pagehide', leave);
  return {
    sample: now => active?.frames?.sample(now, delay.valueAsNumber) ?? neutral,
    destroy() {
      leave();
      window.removeEventListener('pagehide', leave);
      root.replaceChildren();
    },
  };
}
