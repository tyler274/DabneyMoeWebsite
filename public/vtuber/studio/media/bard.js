import { mouth } from './media.js';
import { performanceTrack } from './performance.js';
import { mountStage } from './stage.js';
import { mountFollow } from './follow.js';

const silent = { active: false, open: 0, form: 0 };
const clock = seconds => {
  const s = Math.floor(seconds);
  const pad = n => String(n).padStart(2, '0');
  return `${s >= 3600 ? `${Math.floor(s / 3600)}:${pad(Math.floor(s / 60) % 60)}` : Math.floor(s / 60)}:${pad(s % 60)}`;
};

export function mountBard(root, avatar, output) {
  const get = id => root.querySelector('#' + id);
  const book = get('book'), cues = get('cues'), audio = get('narration');
  const play = get('play-book'), position = get('book-position'), speed = get('book-speed');
  const reduced = get('reduce-motion'), preference = matchMedia('(prefers-reduced-motion: reduce)');
  const status = text => { get('bard-status').textContent = text; };
  const notice = text => { get('play-status').textContent = text; };
  const stage = mountStage(root, avatar, output, audio);
  let url, worker, track, digest, context, source, analyse;
  const follow = mountFollow(root, audio, stage, () => track);
  let revision = 0;
  const motion = () => { reduced.checked = preference.matches; };
  motion();
  preference.addEventListener('change', motion);

  function resetCues() {
    revision++;
    worker?.terminate();
    worker = track = null;
    stage.bind(null);
  }
  function clear() {
    stage.reset();
    resetCues();
    digest = null;
    audio.pause();
    audio.removeAttribute('src');
    audio.load();
    if (url) URL.revokeObjectURL(url);
    url = null;
    cues.value = '';
    play.disabled = position.disabled = cues.disabled = true;
    play.textContent = 'Play';
    position.removeAttribute('aria-valuetext');
    position.value = position.max = 0;
    get('book-time').textContent = '0:00 / 0:00';
    notice('');
  }
  book.onchange = () => {
    clear();
    const file = book.files[0];
    if (!file) return status('Choose a local recording.');
    status('Opening recording...');
    // Some desktop file pickers classify M4B as application/octet-stream.
    const blob = /\.m4[ab]$/i.test(file.name) ? file.slice(0, file.size, 'audio/mp4') : file;
    url = URL.createObjectURL(blob);
    // WebKitGTK stalls at time zero if routed to Web Audio after metadata loads.
    if (!source) {
      try {
        context ??= new AudioContext();
        const mix = context.createGain();
        mix.connect(context.destination);
        source = context.createMediaElementSource(audio);
        source.connect(mix);
        analyse = mouth(context, source);
        stage.connect(mix);
      } catch { notice('Audio analysis unavailable.'); }
    }
    audio.src = url;
  };
  function updateTime() {
    if (!Number.isFinite(audio.duration)) return;
    position.value = Math.floor(audio.currentTime);
    const time = `${clock(audio.currentTime)} / ${clock(audio.duration)}`;
    position.setAttribute('aria-valuetext', time);
    get('book-time').textContent = time;
  }
  audio.onloadedmetadata = () => {
    if (!url) return;
    if (!Number.isFinite(audio.duration) || audio.duration <= 0) {
      clear();
      return status('Cannot determine the recording duration. Choose a compatible local recording.');
    }
    play.disabled = position.disabled = cues.disabled = false;
    position.max = Math.ceil(audio.duration);
    audio.playbackRate = Number(speed.value);
    updateTime();
    status('Audio ready. Add matching cues for expressions.');
  };
  audio.onerror = () => {
    if (!url) return;
    clear();
    status('Cannot play this recording here. Try a local WAV or MP3 and cues exported for that file.');
  };
  cues.onchange = async () => {
    resetCues();
    const selected = cues.files[0];
    if (!selected) return status('No cues. Audio is still available.');
    const request = revision;
    function fail(message) {
      if (request !== revision) return;
      resetCues();
      status(`${message} Playing without cues.`);
    }
    status('Checking the recording locally. You can listen now.');
    try {
      if (selected.size > 32 * 1024 ** 2) return fail('Cue file exceeds 32 MiB.');
      const data = JSON.parse(await selected.text());
      if (request !== revision) return;
      const bind = hash => {
        if (request !== revision) return;
        worker?.terminate();
        worker = null;
        if (!hash) return fail('Cannot verify recording.');
        digest = hash;
        try {
          track = performanceTrack(data, Math.round(audio.duration * 1000), hash);
          if (!follow.active()) stage.bind(track);
          status(`Verified ${track.edition} performance. ${data.cues.length} cues.`);
        } catch (error) { fail(error.message); }
      };
      if (digest) return bind(digest);
      worker = new Worker(new URL('./recording-worker.js', import.meta.url));
      worker.onerror = () => fail('Cannot verify recording.');
      worker.onmessage = event => bind(event.data);
      worker.postMessage(book.files[0]);
    } catch { fail('Cannot read performance.json.'); }
  };

  play.onclick = () => {
    if (!audio.paused) return audio.pause();
    if (source) context.resume().catch(() => notice('Audio output unavailable. Reopen the recording to retry.'));
    if (analyse) notice('');
    audio.play().catch(error => {
      if (error.name !== 'AbortError') notice('Playback failed. Try a compatible local format.');
    });
  };
  audio.onplay = () => {
    if (follow.active()) return audio.pause();
    play.textContent = 'Pause';
  };
  audio.onpause = () => { play.textContent = 'Play'; };
  audio.ontimeupdate = updateTime;
  speed.onchange = () => { audio.playbackRate = Number(speed.value); };
  position.oninput = () => { audio.currentTime = Math.min(audio.duration, position.valueAsNumber); };
  return {
    audio,
    draw: stage.draw,
    hideStage: stage.hide,
    leave() {
      follow.disconnect();
      audio.pause();
      stage.hide();
    },
    sample(now) {
      if (follow.active()) return follow.sample(now, reduced.checked);
      const positionMs = audio.currentTime * 1000;
      const { face = {}, cue = null, sceneId } = !audio.ended && track ? track.at(positionMs, reduced.checked) : {};
      const sounding = !audio.paused && !audio.seeking && audio.readyState >= 3 && !reduced.checked && (!track || cue);
      const speech = sounding && analyse ? analyse(now) : silent;
      return { positionMs, cue, sceneId, face, speech };
    },
    destroy() {
      follow.disconnect();
      preference.removeEventListener('change', motion);
      clear();
      stage.destroy();
      source?.disconnect();
      context?.close();
    },
  };
}
