const moods = {
  // pitch, left brow, right brow, smile
  neutral: [0, 0, 0, 0], relief: [3, .35, .35, .45], suspicion: [-4, .85, .12, 0],
  joy: [5, .65, .65, .95], fear: [-5, .95, .95, 0], anger: [-8, .08, .08, 0], sadness: [-6, .48, .48, 0],
};
const id = value => typeof value === 'string' && value.trim().length > 0;
const smooth = x => {
  const t = Math.min(1, Math.max(0, x));
  return t * t * (3 - 2 * t);
};

// Half-open media intervals. No elapsed-time state to replay on a seek.
export function performanceTrack(data, durationMs, digest) {
  if (data?.version !== 1 || !['faithful', 'study'].includes(data.edition) ||
      !Number.isSafeInteger(data.durationMs) || data.durationMs <= 0 ||
      typeof data.recordingSha256 !== 'string' || !/^[0-9a-f]{64}$/.test(data.recordingSha256) ||
      !Array.isArray(data.cues) || !data.cues.length) throw Error('Invalid performance file.');
  if (digest !== data.recordingSha256) throw Error('Cues belong to a different recording.');
  // MP4 edit lists and AAC frame rounding can differ by one packet between decoders.
  if (!Number.isFinite(durationMs) || Math.abs(data.durationMs - durationMs) > 50) {
    throw Error('Cue duration does not match the recording.');
  }
  const roles = new Map([['narrator', 0]]);
  let end = 0, nextGesture = 0;
  const turns = data.cues.map((cue, index) => {
    if (!Number.isSafeInteger(cue?.startMs) || !Number.isSafeInteger(cue.endMs) ||
        cue.startMs < end || cue.endMs <= cue.startMs || cue.endMs > data.durationMs ||
        !id(cue.sourceId) || !id(cue.sceneId) || !id(cue.role) ||
        !id(cue.mood) || !Object.hasOwn(moods, cue.mood) || typeof cue.uncertain !== 'boolean' ||
        !Number.isFinite(cue.intensity) || cue.intensity < 0 || cue.intensity > 1 ||
        !['source', 'commentary', 'warning'].includes(cue.kind)) throw Error(`Invalid cue ${index + 1}.`);
    end = cue.endMs;
    const length = end - cue.startMs;
    const restrained = cue.uncertain || cue.kind !== 'source';
    if (!restrained && !roles.has(cue.role)) {
      const n = roles.size - 1;
      roles.set(cue.role, (n % 2 ? 1 : -1) * (1 - .2 * (Math.floor(n / 2) % 4)));
    }
    const side = restrained ? 0 : roles.get(cue.role);
    const [pitch, left, right, smile] = moods[cue.mood];
    const weight = smooth(length / 400);
    const mood = cue.intensity * (restrained ? .1 : side ? 1 : .4) * weight;
    const turn = side * weight;
    const pose = {
      yaw: 16 * turn, gazeX: .58 * turn, roll: 4 * turn, pitch: pitch * mood,
      browL: left * mood, browR: right * mood, smile: smile * mood,
      bodyYaw: 9 * turn, bodyRoll: 2 * turn, bodyPitch: pitch * mood * .5,
    };
    const gesture = side && mood >= .55 && length >= 1200 && cue.startMs >= nextGesture;
    if (gesture) nextGesture = end + 5000;
    return { cue, pose, gesture, side };
  });

  function at(ms, reduced = false) {
    let lo = 0, hi = turns.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (turns[mid].cue.startMs <= ms) lo = mid + 1;
      else hi = mid;
    }
    const current = turns[lo - 1];
    if (!current) return { cue: null, face: {} };
    const { cue, pose, gesture, side } = current;
    const active = ms < cue.endMs ? cue : null;
    // Hold the current set through gaps until the next verified boundary.
    const sceneId = cue.sceneId;
    if (reduced) return { cue: active, sceneId, face: {} };
    const age = ms - cue.startMs;
    const previous = turns[lo - 2];
    const blend = smooth(age / 220);
    const hold = 1 - smooth((ms - cue.endMs - 280) / 520);
    const from = previous ? (1 - blend) * (1 - smooth((ms - previous.cue.endMs - 280) / 520)) : 0;
    const face = { bodyVisible: 1 };
    for (const key in pose) face[key] = pose[key] * blend * hold + (from ? previous.pose[key] * from : 0);
    if (gesture && age < 1100) {
      const lift = Math.sin(Math.PI * age / 1100) ** 2;
      face[side < 0 ? 'armL' : 'armR'] = {
        upper: [-12 * lift, 0, -side * 8 * lift], lower: [-28 * lift, 0, 0], hand: [0, side * 10 * lift, 0],
      };
    }
    return { cue: active, sceneId, face };
  }
  return { edition: data.edition, at, sceneIds: [...new Set(turns.map(({ cue }) => cue.sceneId))] };
}
