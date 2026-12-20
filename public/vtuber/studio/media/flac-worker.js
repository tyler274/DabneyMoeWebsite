// One worker per encode or replay. Only the studio's own mono PCM16 takes enter the decoder.
self.FLAC_SCRIPT_LOCATION = new URL('./', self.location.href).href;
importScripts('libflac.min.wasm.js');

let encoder, metadata;
const chunks = [];

function decode(bytes, samples) {
  const decoder = Flac.create_libflac_decoder(true);
  const output = new Float32Array(samples);
  let offset = 0, written = 0, failed = false;
  function read(size) {
    const buffer = bytes.subarray(offset, offset + size);
    offset += buffer.length;
    return { buffer, readDataLength: buffer.length };
  }
  function write([channel]) {
    const pcm = new Int16Array(channel.buffer, channel.byteOffset, channel.byteLength / 2);
    for (const value of pcm) output[written++] = value / 32768;
  }
  if (!decoder || Flac.init_decoder_stream(decoder, read, write, () => { failed = true; }) ||
      !Flac.FLAC__stream_decoder_process_until_end_of_stream(decoder) ||
      !Flac.FLAC__stream_decoder_finish(decoder) || failed || written !== samples) {
    throw Error('FLAC replay failed.');
  }
  postMessage({ output }, [output.buffer]);
}

let samples = 0, rate, origin;
function start(sampleRate) {
  rate = sampleRate;
  encoder = Flac.create_libflac_encoder(rate, 1, 16, 5, 0, false);
  if (!encoder || Flac.init_encoder_stream(encoder, chunk => chunks.push(chunk), info => { metadata = info; })) {
    throw Error('Cannot initialize FLAC encoder.');
  }
}

function encode(pcm) {
  if (!Flac.FLAC__stream_encoder_process_interleaved(encoder, pcm, pcm.length)) throw Error('FLAC encoding failed.');
  samples += pcm.length;
}

function capture(frame) {
  if (!encoder) {
    start(frame.sampleRate);
    origin = frame.timestamp;
  }
  if (frame.sampleRate !== rate) throw Error('Microphone sample rate changed during capture.');
  // WebM keeps source discontinuities in its timestamps. FLAC has only sample
  // positions. Restore holes before the next packet, ignoring callback jitter.
  let gap = Math.round((frame.timestamp - origin) * rate / 1e6) - samples;
  if (gap > rate * 0.025) {
    while (gap > 0) {
      const silence = new Int32Array(Math.min(gap, 4096));
      encode(silence);
      gap -= silence.length;
    }
  }
  const mono = new Float32Array(frame.numberOfFrames);
  const plane = new Float32Array(frame.numberOfFrames);
  for (let i = 0; i < frame.numberOfChannels; i++) {
    frame.copyTo(plane, { planeIndex: i, format: 'f32-planar' });
    for (let j = 0; j < mono.length; j++) mono[j] += plane[j] / frame.numberOfChannels;
  }
  return mono;
}

self.onmessage = ({ data }) => {
  if (data.bytes) return decode(data.bytes, data.samples);
  if (data.rate) {
    start(data.rate);
    postMessage({ started: true });
  } else if (data.pcm || data.frame) {
    let pcm = data.pcm;
    if (data.frame) {
      try { pcm = capture(data.frame); } finally { data.frame.close(); }
    }
    encode(Int32Array.from(pcm, x => Math.max(-32768, Math.min(32767, Math.round(x * 32768)))));
  } else if (data.finish) {
    if (!samples || !Flac.FLAC__stream_encoder_finish(encoder)) throw Error('No converted audio recorded.');
    // Streaming output cannot seek back to fill STREAMINFO until the last block.
    const header = chunks[1];
    header[17] = (header[17] & 0xf0) | Math.floor(samples / 2 ** 32);
    new DataView(header.buffer, header.byteOffset).setUint32(18, samples);
    header.set(metadata.md5sum.match(/../g).map(pair => parseInt(pair, 16)), 22);
    postMessage({ audio: new Blob(chunks, { type: 'audio/flac' }), samples, rate });
  }
};

if (Flac.isReady()) postMessage({ ready: true });
else Flac.on('ready', () => postMessage({ ready: true }));
