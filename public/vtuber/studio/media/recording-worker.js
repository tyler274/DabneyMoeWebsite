importScripts('./sha256.min.js');

self.onmessage = async ({ data: file }) => {
  try {
    const hash = self.sha256.create();
    const chunk = 1024 * 1024;
    for (let offset = 0; offset < file.size; offset += chunk) {
      hash.update(await file.slice(offset, offset + chunk).arrayBuffer());
    }
    self.postMessage(hash.hex());
  } catch {
    self.postMessage(null);
  }
};
