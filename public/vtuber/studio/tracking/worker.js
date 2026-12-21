import { FaceLandmarker, PoseLandmarker, FilesetResolver } from './vendor/vision_bundle.mjs';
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

// MediaPipe consumes and clears ModuleFactory for each graph. A distinct
// module URL reruns the loader in this worker without a second vendor copy.
const poseFiles = { ...files, wasmLoaderPath: `${files.wasmLoaderPath}#pose` };
const poseDetector = await PoseLandmarker.createFromOptions(poseFiles, {
  baseOptions: { modelAssetPath: new URL('pose_landmarker_lite.task', vendor).href },
  runningMode: 'VIDEO',
  numPoses: 1,
});

self.onmessage = ({ data: { bitmap, time } }) => {
  try {
    const pose = unpack(detector.detectForVideo(bitmap, time), poseDetector.detectForVideo(bitmap, time));
    self.postMessage({ time, pose });
  } finally {
    bitmap.close();
  }
};
self.postMessage({ ready: true });
