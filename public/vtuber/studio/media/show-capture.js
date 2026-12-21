import { videoType } from './media.js';

// One user-started, independently playable clip at a time. Never capture a
// window or a device: only the composited canvas and the local playback mix.
export function mountShowCapture(root, canvas, audio) {
  const get = id => root.querySelector('#' + id);
  const rights = get('rights'), clean = get('clean'), start = get('record-show'), stop = get('stop-show');
  const review = get('review-show'), save = get('save-show'), clip = get('clip');
  const status = message => { get('show-status').textContent = message; };
  let mix, active, url, rendered = false, playing = false;
  const limit = 64 * 1024 ** 2;

  function refresh() {
    clean.disabled = !rights.checked || !rendered || !canvas.requestFullscreen;
    start.disabled = !rights.checked || !rendered || !mix || !playing || !!active || !!url;
    stop.disabled = !active || active.stopping;
  }
  function release() {
    const rec = active;
    active = null;
    clearTimeout(rec.timer);
    if (rec.encoder?.state === 'recording') rec.encoder.stop();
    if (rec.dest) mix.disconnect(rec.dest);
    for (const stream of [rec.video, rec.dest?.stream]) stream?.getTracks().forEach(track => track.stop());
    refresh();
  }
  function discard() {
    review.pause();
    review.removeAttribute('src');
    review.load();
    save.removeAttribute('href');
    if (url) URL.revokeObjectURL(url);
    url = null;
    clip.hidden = true;
    status('');
    refresh();
  }
  function finish() {
    const rec = active;
    if (!rec || rec.stopping) return;
    rec.stopping = true;
    refresh();
    clearTimeout(rec.timer);
    rec.timer = setTimeout(() => {
      if (active !== rec) return;
      release();
      status('Recorder did not finish. Clip discarded.');
    }, 10000);
    if (rec.encoder.state === 'recording') rec.encoder.stop();
  }
  start.onclick = () => {
    if (start.disabled || audio.paused || audio.seeking || audio.readyState < 3) return;
    const rec = active = {};
    try {
      const mimeType = videoType();
      if (!mimeType || !canvas.captureStream || mix.context.state !== 'running') throw Error();
      rec.video = canvas.captureStream(30);
      rec.dest = mix.context.createMediaStreamDestination();
      mix.connect(rec.dest);
      const tracks = [...rec.video.getVideoTracks(), ...rec.dest.stream.getAudioTracks()];
      if (tracks.length !== 2 || tracks.some(track => track.readyState !== 'live')) throw Error();
      for (const track of tracks) track.onended = () => { if (active === rec) finish(); };
      const encoder = rec.encoder = new MediaRecorder(new MediaStream(tracks), { mimeType, videoBitsPerSecond: 2500000 });
      const chunks = [];
      let bytes = 0;
      encoder.ondataavailable = ({ data }) => {
        if (active !== rec || !data.size) return;
        bytes += data.size;
        if (bytes > limit) {
          release();
          status('Clip exceeded 64 MiB and was discarded. Try a shorter recording.');
        } else chunks.push(data);
      };
      encoder.onerror = () => {
        if (active !== rec) return;
        release();
        status('Recording failed. No clip saved.');
      };
      encoder.onstop = () => {
        if (active !== rec) return;
        release();
        if (!bytes) return status('No clip recorded.');
        url = URL.createObjectURL(new Blob(chunks, { type: mimeType }));
        save.download = mimeType.startsWith('video/mp4') ? 'bard.mp4' : 'bard.webm';
        save.href = review.src = url;
        clip.hidden = false;
        refresh();
        status('Private clip ready. Save or discard before recording another.');
      };
      encoder.start(1000);
      rec.timer = setTimeout(finish, 120000);
      refresh();
      status('Recording the local scene and audio mix.');
    } catch {
      release();
      status('Scene recording unavailable in this runtime. Playback is still available.');
    }
  };
  rights.onchange = () => { if (!rights.checked) finish(); refresh(); };
  clean.onclick = () => canvas.requestFullscreen().catch(() => status('Fullscreen unavailable.'));
  get('discard-show').onclick = discard;
  stop.onclick = finish;
  review.onplay = () => audio.pause();
  const visibility = () => { if (document.hidden) finish(); };
  document.addEventListener('visibilitychange', visibility);
  refresh();
  return {
    connect(node) { mix = node; refresh(); },
    frame() { if (!rendered) { rendered = true; refresh(); } },
    changeAssets() {
      finish();
      rights.checked = false;
      refresh();
    },
    playing(value) {
      playing = value;
      if (value) review.pause();
      else finish();
      refresh();
    },
    reset() {
      finish();
      review.pause();
      rights.checked = rendered = playing = false;
      refresh();
    },
    destroy() {
      document.removeEventListener('visibilitychange', visibility);
      if (active) release();
      discard();
    },
  };
}
