import { performanceTrack } from './performance.js';

// Snap to each Qt position; extrapolate for at most one short packet gap.
export function followClock(bind) {
  let digest, edition, track, seq = 0, position, received;
  return {
    receive(packet, now) {
      if (packet?.type === 'bind') {
        if (!/^[0-9a-f]{64}$/.test(packet.digest) || !['faithful', 'study'].includes(packet.edition) ||
            (packet.track && packet.track.edition !== packet.edition)) throw Error('Invalid recording.');
        digest = packet.digest;
        edition = packet.edition;
        track = packet.track ? performanceTrack(packet.track, packet.track.durationMs, digest) : null;
        position = null;
        bind(track);
        return;
      }
      if (packet?.type !== 'position' || !digest || !Number.isSafeInteger(packet.seq) ||
          packet.seq <= seq || packet.digest !== digest || packet.edition !== edition ||
          !Number.isSafeInteger(packet.ms) || packet.ms < 0 || typeof packet.playing !== 'boolean' ||
          !Number.isFinite(packet.rate) || packet.rate <= 0 || packet.rate > 8 ||
          !Number.isFinite(packet.mouth) || packet.mouth < 0 || packet.mouth > 1) return;
      seq = packet.seq;
      position = packet;
      received = now;
    },
    sample(now, reduced) {
      const age = now - received;
      if (!position || age > 300 || age < 0) return { face: {}, speech: { active: false, open: 0, form: 0 } };
      const positionMs = position.ms + (position.playing ? Math.min(age, 80) * position.rate : 0);
      const { cue, face = {}, sceneId } = track?.at(positionMs, reduced) ?? {};
      const open = position.playing && age < 120 && !reduced ? position.mouth : 0;
      return { positionMs, face, cue, sceneId, speech: { active: open > 0, open, form: 0 } };
    },
  };
}

export function mountFollow(root, audio, stage, localTrack) {
  const get = id => root.querySelector('#' + id);
  const code = get('pair-code'), pair = get('pair'), status = get('follow-status');
  const controls = get('local-book');
  let peer, clock, deadline;
  function disconnect(message = 'Disconnected. Pair again from Read Along to resume.') {
    if (!peer) return;
    const old = peer;
    peer = clock = null;
    clearTimeout(deadline);
    old.close();
    stage.bind(localTrack());
    controls.disabled = code.disabled = false;
    pair.textContent = 'Pair';
    status.textContent = message;
  }
  pair.onclick = () => {
    if (peer) return disconnect();
    const match = /^(\d{1,5}):([A-Za-z0-9_-]{32})$/.exec(code.value.trim());
    code.value = '';
    if (!match || +match[1] < 1024 || +match[1] > 65535) {
      status.textContent = 'Paste the current code from Perform in Studio.';
      return;
    }
    const unavailable = 'Pairing unavailable or expired. Try a fresh code or open a local export.';
    try { peer = new WebSocket(`ws://127.0.0.1:${+match[1]}/`); }
    catch { status.textContent = unavailable; return; }
    const socket = peer;
    audio.pause();
    stage.reset();
    stage.bind(null);
    controls.disabled = code.disabled = true;
    pair.textContent = 'Disconnect';
    status.textContent = 'Waiting for Calibre…';
    clock = followClock(track => {
      stage.bind(track);
      status.textContent = `Following Calibre · ${track?.edition ?? 'audio-reactive only'}. Recording disabled.`;
    });
    const timeout = () => {
      clearTimeout(deadline);
      deadline = setTimeout(() => disconnect(unavailable), 5000);
    };
    timeout();
    socket.onopen = () => { if (peer === socket) socket.send(match[2]); };
    socket.onmessage = event => {
      if (peer !== socket) return;
      try {
        if (typeof event.data !== 'string' || event.data.length > 32 * 1024 ** 2) throw Error();
        clock.receive(JSON.parse(event.data), performance.now());
        timeout();
      } catch { disconnect(unavailable); }
    };
    socket.onerror = socket.onclose = () => { if (peer === socket) disconnect(unavailable); };
  };
  return { disconnect, sample: (now, reduced) => clock?.sample(now, reduced), active: () => !!peer };
}
