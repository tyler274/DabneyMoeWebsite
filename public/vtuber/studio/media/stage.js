import { mountShowCapture } from './show-capture.js';

// The renderer has an opaque clear colour. Frame it with painted scenery
// rather than keying that colour out of the avatar or copying screen pixels.
export function paintScene(ctx, avatar, preset) {
  ctx.drawImage(avatar, 0, 0);
  if (preset === 'plain') return;
  const night = preset === 'night';
  const light = ctx.createRadialGradient(640, 300, 90, 640, 300, 650);
  light.addColorStop(0, night ? '#bde8ff12' : '#ffbf6b1a');
  light.addColorStop(.55, night ? '#30397b24' : '#99442435');
  light.addColorStop(1, night ? '#080b30' : '#301522');
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, 1280, 720);
  if (night) {
    ctx.fillStyle = '#deedff';
    for (let i = 0; i < 80; ++i) ctx.fillRect((i % 2 ? 1000 : 0) + i * 43 % 280, i * 91 % 570, 3, 3);
    ctx.beginPath();
    ctx.arc(1100, 145, 60, 0, 2 * Math.PI);
    ctx.fill();
    ctx.save();
    ctx.translate(185, 535);
    for (const angle of [-.4, .4]) {
      ctx.rotate(angle);
      ctx.fillStyle = '#916746';
      ctx.fillRect(-9, 0, 18, 220);
      ctx.rotate(-angle);
    }
    ctx.rotate(-.52);
    ctx.fillStyle = '#c48c51';
    ctx.fillRect(-100, -20, 220, 40);
    ctx.fillStyle = '#ffdf98';
    ctx.fillRect(92, -30, 34, 60);
    ctx.fillRect(-122, -12, 22, 24);
    ctx.restore();
  } else {
    for (const x of [0, 1050]) {
      ctx.fillStyle = '#4c2930';
      ctx.fillRect(x, 0, 230, 720);
      for (let row = 1; row <= 4; ++row) {
        ctx.fillStyle = '#ae744e';
        ctx.fillRect(x, 170 * row, 230, 12);
        for (let i = 0; i < 6; ++i) {
          const h = 88 + (i * 31 + row * 37) % 56;
          ctx.fillStyle = ['#883f40', '#306068', '#584967'][(i + row) % 3];
          ctx.fillRect(x + 10 + 35 * i, row * 170 - h, 32, h);
          ctx.fillStyle = '#f1ce85';
          ctx.fillRect(x + 12 + 35 * i, row * 170 - h + 16, 28, 5);
        }
      }
    }
  }
}

export function mountStage(root, avatar, canvas, audio) {
  const get = id => root.querySelector('#' + id);
  const set = get('set'), scene = get('scene'), input = get('music'), muted = get('voice-only');
  const status = message => { get('music-status').textContent = message; };
  const capture = mountShowCapture(root, canvas, audio);
  const ctx = canvas.getContext('2d', { alpha: false });
  const music = new Audio();
  music.loop = true;
  const presets = new Map();
  let id, gain, musicUrl, running = false, level = 0;
  function fade(value) {
    if (!gain || value === level) return;
    level = value;
    gain.gain.setTargetAtTime(value, gain.context.currentTime, value < .1 ? .035 : .18);
  }
  function sync() {
    if (!running || muted.checked || !musicUrl || audio.paused || audio.seeking) {
      music.pause();
      fade(0);
      return;
    }
    if (!Number.isFinite(music.duration) || !music.duration) return;
    const offset = audio.currentTime % music.duration;
    if (Math.abs(music.currentTime - offset) > .15) music.currentTime = offset;
    music.playbackRate = audio.playbackRate;
    if (music.paused) music.play().catch(error => {
      if (error.name !== 'AbortError') status('Music unavailable. Narration continues.');
    });
  }
  const play = () => {
    if (audio.paused || audio.seeking || audio.readyState < 3) return;
    running = true;
    capture.playing(true);
    sync();
  };
  const pause = () => { running = false; capture.playing(false); sync(); };
  // Re-anchor at transport changes, not on each timeupdate. WebKit can
  // otherwise keep seeking the ambience before its decoder catches up.
  const listeners = { playing: play, pause, ended: pause, waiting: pause, seeking: pause, seeked: play, ratechange: sync };
  for (const [event, fn] of Object.entries(listeners)) audio.addEventListener(event, fn);
  function clearMusic() {
    music.pause();
    music.removeAttribute('src');
    music.load();
    if (musicUrl) URL.revokeObjectURL(musicUrl);
    musicUrl = null;
    muted.checked = true;
    fade(0);
    status('');
  }
  music.onloadedmetadata = sync;
  music.onerror = () => { if (musicUrl) status('Cannot play this music file. Try another local track.'); };
  input.onchange = () => {
    capture.changeAssets();
    clearMusic();
    const file = input.files[0];
    if (!file) return;
    music.src = musicUrl = URL.createObjectURL(file);
    muted.checked = false;
    status('Looping local music. Volume lowers under narration.');
  };
  muted.onchange = sync;
  set.onchange = () => { if (presets.has(id)) presets.get(id).name = set.value; };
  function select(next) {
    id = next;
    const choice = presets.get(id);
    set.disabled = !choice;
    set.value = choice?.name ?? 'plain';
    scene.textContent = choice ? `Scene ${choice.number} of ${presets.size}` : '';
  }
  function hide() {
    capture.reset();
    canvas.hidden = true;
    avatar.hidden = false;
  }
  return {
    connect(mix) {
      capture.connect(mix);
      gain = mix.context.createGain();
      gain.gain.value = 0;
      mix.context.createMediaElementSource(music).connect(gain).connect(mix);
      input.disabled = false;
    },
    bind(track) {
      presets.clear();
      track?.sceneIds.forEach((key, index) => presets.set(key, { number: index + 1, name: 'plain' }));
      select(null);
    },
    draw({ sceneId, cue, speech }) {
      if (id !== sceneId) select(sceneId);
      if (running && !music.paused) fade(cue || speech.active ? .045 : .2);
      paintScene(ctx, avatar, set.value);
      canvas.hidden = false;
      avatar.hidden = true;
      capture.frame();
    },
    hide,
    reset() {
      pause();
      capture.reset();
      clearMusic();
      input.value = '';
    },
    destroy() {
      for (const [event, fn] of Object.entries(listeners)) audio.removeEventListener(event, fn);
      capture.destroy();
      clearMusic();
      gain?.disconnect();
    },
  };
}
