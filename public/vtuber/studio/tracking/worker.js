import { FaceLandmarker, FilesetResolver } from './vendor/vision_bundle.mjs';
import { unpack } from './pose.js';

const vendor = new URL('./vendor/', import.meta.url);
const files = await FilesetResolver.forVisionTasks(vendor.href.slice(0, -1), true);
const detector = await FaceLandmarker.createFromOptions(files, {
  baseOptions: { modelAssetPath: new URL('face_landmarker.task', vendor).href },
  runningMode: 'VIDEO',
  numFaces: 1,
  outputFaceBlendshapes: true,
  outputFacialTransformationMatrixes: true,
});

self.onmessage = ({ data: { bitmap, time } }) => {
  try {
    const pose = unpack(detector.detectForVideo(bitmap, time));
    self.postMessage({ time, pose });
  } finally {
    bitmap.close();
  }
};
self.postMessage({ ready: true });
