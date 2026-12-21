// Both the tracking worker and the studio import the same local renderer.
// wasm-bindgen initialization is idempotent within each realm. Node tests
// may point at a private wasm-bindgen output directory instead.
const node = import.meta.url.startsWith('file:') && typeof process !== 'undefined' && process.versions?.node;
let url = new URL('../renderer.js', import.meta.url);
if (node && process.env.VT_TRACKING_BINDINGS) {
  const { pathToFileURL } = await import('node:url');
  url = pathToFileURL(`${process.env.VT_TRACKING_BINDINGS}/renderer.js`);
}
const renderer = await import(url.href);
if (node) {
  const { readFile } = await import('node:fs/promises');
  await renderer.default({ module_or_path: await readFile(new URL('renderer_bg.wasm', url)) });
} else {
  await renderer.default();
}

const zero = Object.freeze([0, 0, 0]);
const restArm = Object.freeze({ upper: zero, lower: zero, hand: zero });
export const neutral = Object.freeze({
  yaw: 0, pitch: 0, roll: 0, gazeX: 0, gazeY: 0,
  blinkL: 0, blinkR: 0, browL: 0, browR: 0, smile: 0, open: 0,
  bodyYaw: 0, bodyPitch: 0, bodyRoll: 0, bodyVisible: 0,
  armL: restArm, armR: restArm,
});

export function unpack(face, body) {
  return renderer.tracking_unpack(
    face?.facialTransformationMatrixes?.[0]?.data ?? [],
    face?.faceBlendshapes?.[0]?.categories ?? [],
    body?.worldLandmarks?.[0] ?? [],
  );
}

export const timeline = () => new renderer.TrackingTimeline();
