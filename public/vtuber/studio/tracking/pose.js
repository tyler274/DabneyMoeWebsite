// Mirrored preview. Positive yaw/gazeX point screen right, pitch/gazeY up,
// roll clockwise. L/R name the avatar's anatomical sides (L is screen right).
export const neutral = Object.freeze({
  yaw: 0, pitch: 0, roll: 0, gazeX: 0, gazeY: 0,
  blinkL: 0, blinkR: 0, browL: 0, browR: 0, smile: 0, open: 0,
});
const clamp = (x, min, max) => Math.max(min, Math.min(max, x));
const degrees = 180 / Math.PI;

export function unpack(result) {
  const m = result.facialTransformationMatrixes[0]?.data;
  const scores = result.faceBlendshapes[0]?.categories;
  if (!m || !scores) return null;
  const s = Object.fromEntries(scores.map(c => [c.categoryName, c.score]));
  return {
    yaw: -degrees * Math.atan2(m[8], m[10]),
    pitch: degrees * Math.asin(clamp(m[9], -1, 1)),
    roll: degrees * Math.atan2(m[1], m[0]),
    gazeX: s.eyeLookOutRight + s.eyeLookInLeft - s.eyeLookOutLeft - s.eyeLookInRight,
    gazeY: s.eyeLookUpLeft + s.eyeLookUpRight - s.eyeLookDownLeft - s.eyeLookDownRight,
    blinkL: s.eyeBlinkRight, blinkR: s.eyeBlinkLeft,
    browL: s.browOuterUpRight + s.browInnerUp * 0.5,
    browR: s.browOuterUpLeft + s.browInnerUp * 0.5,
    smile: (s.mouthSmileLeft + s.mouthSmileRight) / 2,
    open: s.jawOpen,
  };
}

// Capture times stay in the window's clock domain, including worker latency.
export function timeline() {
  const history = [];
  let baseline = neutral;
  let latest;
  let smooth = neutral;
  let previousTime;

  return {
    push(time, pose) {
      latest = pose && { time, pose };
      history.push({ time, pose });
      while (history[0].time < time - 1500) history.shift();
    },
    calibrate(now) {
      if (!latest || now - latest.time > 250) return false;
      baseline = latest.pose;
      history.length = 0;
      smooth = neutral;
      return true;
    },
    sample(now, delay) {
      const at = now - delay;
      const frame = history.findLast(f => f.time <= at);
      const pose = frame && at - frame.time < 250 && frame.pose;
      const dt = Math.max(0, now - (previousTime ?? now - 16));
      previousTime = now;
      const output = {};
      for (const key in neutral) {
        const delta = pose ? pose[key] - baseline[key] : 0;
        const blink = key.startsWith('blink');
        let target;
        if (key === 'yaw' || key === 'pitch' || key === 'roll') {
          target = clamp(delta, -60, 60);
        } else if (key.startsWith('gaze')) {
          target = clamp(delta, -1, 1);
        } else {
          target = clamp(delta / Math.max(0.2, 1 - baseline[key]), 0, 1);
        }
        const decay = Math.exp(-dt / (!pose ? 100 : blink ? 20 : 55));
        const value = target + (smooth[key] - target) * decay;
        output[key] = Math.abs(value) < 0.0001 ? 0 : value;
      }
      smooth = output;
      return output;
    },
  };
}
