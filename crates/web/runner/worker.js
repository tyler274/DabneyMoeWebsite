// Classic worker: Emscripten spawns its pthread pool from this same origin.
const phase = message => postMessage({message});
const fail = error => postMessage({error});
const digest = async bytes => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
  b => b.toString(16).padStart(2, '0')).join('');

async function probe() {
  if (!self.crossOriginIsolated || !WebAssembly.Suspending || !WebAssembly.promising) {
    return fail('Shared memory isolation and JSPI are required.');
  }
  new WebAssembly.Memory({initial: 1, maximum: 65536, shared: true});
  const adapter = await navigator.gpu?.requestAdapter();
  if (!adapter?.features.has('shader-f16') || adapter.info?.isFallbackAdapter ||
      adapter.limits.maxStorageBufferBindingSize < 128 * 1024 ** 2 ||
      adapter.limits.maxBufferSize < 256 * 1024 ** 2) {
    return fail('A hardware WebGPU adapter with shader-f16 and larger buffer limits is required.');
  }
  self.onmessage = ({data}) => {
    self.onmessage = null;
    WebAssembly.instantiate(data.controller).then(instance => generate(data, instance.exports))
      .catch(() => fail('Could not load or run the model. Check available memory and try again.'));
  };
  postMessage({ready: true});
}
probe().catch(() => fail('Local runtime unavailable. Check browser support and runtime installation.'));

async function generate({file, text}, controller) {
  const input = new TextEncoder().encode(text);
  if (input.length > 120) return fail('Enter up to 120 English letters and punctuation.');
  new Uint8Array(controller.memory.buffer, controller.input(), input.length).set(input);
  const length = controller.prepare(input.length);
  if (!length) return fail('Enter English words with simple punctuation.');
  const request = new Uint8Array(controller.memory.buffer, controller.output(), length).slice();
  if (file?.size !== 1350296096) return fail('Wrong GGUF size. Select the linked model.');
  phase('Checking model SHA-256...');
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (await digest(bytes) !== '0e5a721edd1b08d9067ef66f40ded609a6b14f5a8445c703f9869736cabd350a') {
    return fail('Wrong GGUF checksum. Select the linked model.');
  }
  phase('Verifying the reference recording...');
  const reference = await (await fetch('target.wav')).arrayBuffer();
  if (await digest(reference) !== '13d4c957156acd5f87457bc20c28edb4681cbf63c21f6fbce1c0855bd97ca01a') {
    return fail('Reference verification failed.');
  }
  phase('Loading audio.cpp and initializing the GPU...');
  importScripts('audiocpp_cli.js');
  let wall;
  const mod = await createAudioCpp({
    locateFile: () => 'audiocpp_cli.wasm',
    mainScriptUrlOrBlob: new URL('audiocpp_cli.js', location.href).href,
    printErr() {}, // Engine diagnostics may contain user text.
    print(line) {
      if (line.startsWith('[TIMING] session.prepare_ms ')) phase('Generating speech...');
      const match = line.match(/^\[TIMING\] request\.speech\.wall_ms (\S+)/);
      if (match) wall = Number(match[1]);
    },
  });
  mod.FS.mkdir('/out');
  mod.FS.writeFile('/model.gguf', bytes, {canOwn: true});
  mod.FS.writeFile('/ref.wav', new Uint8Array(reference));
  mod.FS.writeFile('/requests.json', request);
  const code = await mod.callMain(['--task', 'tts', '--family', 'omnivoice', '--model', '/model.gguf',
    '--backend', 'webgpu', '--threads', '1', '--request-sequence', '/requests.json', '--out-dir', '/out', '--log']);
  if (code !== 0 || !Number.isFinite(wall) || wall <= 0) return fail('No valid speech result.');
  const audio = mod.FS.readFile('/out/speech.wav');
  postMessage({audio, wall}, [audio.buffer]);
}
