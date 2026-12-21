// NODE_PATH=... CHROMIUM=... node scripts/test-vtuber-sync.cjs [--short]
// Requires playwright-core, curl, espeak-ng, ffmpeg and ffprobe. No real devices.
// Set TAKE to the printed directory to repeat analysis on the same files.
// Use --synthetic for a drawn face instead of fetching the pinned NASA portrait.
const { chromium } = require('playwright-core');
const assert = require('node:assert/strict');
const { execFileSync: run } = require('node:child_process');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const os = require('node:os');
const seconds = process.argv.includes('--short') ? 20 : 300;
const studio = path.resolve(__dirname, '../public/vtuber/studio');

async function record(dir) {
  const synthetic = process.argv.includes('--synthetic');
  const portrait = synthetic ? null : process.env.PORTRAIT ? fs.readFileSync(process.env.PORTRAIT) :
    run('curl', ['-fsSL', 'https://raw.githubusercontent.com/scikit-image/scikit-image/v0.24.0/skimage/data/astronaut.png']);
  if (!synthetic) assert.equal(createHash('sha256').update(portrait).digest('hex'), '88431cd9653ccd539741b555fb0a46b61558b301d4110412b5bc28b5e3ea6cb5');
  // Optional operator-supplied test phrase (converted locally, 1-3 seconds, no long pauses).
  const phrase = path.join(dir, 'voice.wav');
  if (process.env.CONVERTED_WAV) fs.copyFileSync(process.env.CONVERTED_WAV, phrase);
  else run('espeak-ng', ['-w', phrase, '-a', '180', 'Ah, testing one two three.']);
  console.log(process.env.CONVERTED_WAV ? 'Replay of supplied converted fixture' : 'Synthetic eSpeak fixture (not MeanVC2)');
  const server = http.createServer((req, res) => {
    if (req.url === '/portrait.png') return res.end(portrait);
    if (req.url === '/voice.wav') return res.end(fs.readFileSync(path.join(dir, 'voice.wav')));
    const file = req.url === '/' ? '/index.html' : req.url;
    if (file === '/favicon.ico') return res.writeHead(204).end();
    if (!/^\/(?:\w+\/)*[\w.-]+\.\w+$/.test(file) || !fs.existsSync(path.join(studio, file))) return res.writeHead(404).end();
    const mime = { js: 'text/javascript', mjs: 'text/javascript', wasm: 'application/wasm', css: 'text/css', html: 'text/html' };
    res.setHeader('Content-Type', mime[file.split('.').pop()] || 'application/octet-stream');
    fs.createReadStream(path.join(studio, file)).pipe(res);
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  let browser;
  try {
    browser = await chromium.launch({ executablePath: process.env.CHROMIUM, chromiumSandbox: true,
      args: ['--use-fake-device-for-media-stream', '--enable-gpu', '--autoplay-policy=no-user-gesture-required'] });
    const page = await browser.newPage({ serviceWorkers: 'block' });
    const origin = `http://127.0.0.1:${server.address().port}`;
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('websocket', socket => errors.push(socket.url()));
    await page.route('**/*', route => {
      const r = route.request(), url = new URL(r.url());
      if (url.origin === origin && !url.search && r.method() === 'GET') return route.continue();
      errors.push(r.url()); return route.abort();
    });
    await page.addInitScript(() => {
      navigator.mediaDevices.getUserMedia = async () => { throw Error('Unexpected device access'); };
      const Recorder = window.MediaRecorder;
      window.MediaRecorder = class extends Recorder {
        constructor(stream, options) {
          const [track] = stream.getVideoTracks();
          if (stream.getTracks().length !== 2 || stream.getAudioTracks().length !== 1 ||
              document.querySelectorAll('canvas').length !== 1 || track?.canvas !== document.querySelector('#program')) {
            throw Error('Only the avatar canvas and converted audio may be recorded');
          }
          super(stream, options);
        }
      };
    });
    page.on('console', msg => { if (msg.type() === 'error' || msg.text().startsWith('take ')) console.log(msg.text()); });
    await page.goto(origin);
    await page.waitForSelector('#rate');
    await page.evaluate(async syntheticFace => {
      const portrait = new Image();
      portrait.src = syntheticFace || '/portrait.png';
      await portrait.decode();
      const source = document.createElement('canvas');
      source.width = source.height = 480;
      const ctx = source.getContext('2d');
      const crop = syntheticFace ? [0, 0, 480, 480] : [110, 0, 240, 240];
      setInterval(() => ctx.drawImage(portrait, ...crop, 0, 0, 480, 480), 1000 / 30);
      window.faces = [];
      window.rates = [];
      new MutationObserver(() => rates.push(Number(document.querySelector('#rate').textContent.match(/(\d+) fps/)[1])))
        .observe(document.querySelector('#rate'), { childList: true });
      window.Worker = class extends Worker {
        constructor(...args) {
          super(...args);
          this.addEventListener('message', ({ data }) => { if (data.pose?.faceVisible) faces.push(performance.now()); });
        }
      };
      const audio = new AudioContext();
      const voice = await audio.decodeAudioData(await fetch('/voice.wav').then(r => r.arrayBuffer()));
      const mic = audio.createMediaStreamDestination();
      const deviceId = 'virtual', label = 'nihilux_123';
      const [track] = mic.stream.getAudioTracks();
      Object.defineProperty(track, 'label', { value: label });
      track.getSettings = () => ({ deviceId });
      navigator.mediaDevices.enumerateDevices = async () => [{ kind: 'audioinput', deviceId, label }];
      navigator.mediaDevices.getUserMedia = async constraints => {
        if (constraints.audio === false && constraints.video) return source.captureStream(30);
        if (constraints.audio.deviceId.exact !== deviceId) throw Error('Unexpected microphone');
        return mic.stream;
      };
      if (voice.duration < 1 || voice.duration > 3) throw Error('Expected a 1-3 second speech fixture');
      window.speak = duration => {
        // Keep the synthetic source graph active through silence, as a live
        // microphone would be. Avoid starting a new graph on each cue.
        const start = audio.currentTime;
        for (let t = 6; t < duration; t += 5) {
          const clip = audio.createBufferSource();
          clip.buffer = voice;
          clip.connect(mic);
          clip.start(start + t);
        }
      };
    }, synthetic ? require('./test-vtuber-take.cjs').syntheticFace : null);
    await page.waitForFunction(() => /3D|unavailable|failed/.test(document.querySelector('#state').textContent));
    assert.match(await page.innerText('#state'), /3D/);
    await page.fill('#zoom', '1.7');
    await page.click('#tracking button');
    await page.waitForFunction(() => faces.length >= 15);
    await page.getByText('Set neutral face').click();
    await page.click('#list-mics');
    await page.selectOption('#converted-mic', 'virtual');
    await page.click('#connect-mic');
    const preview = await page.evaluate(async () => {
      const start = performance.now();
      faces.length = rates.length = 0;
      await new Promise(resolve => setTimeout(resolve, 6000));
      return { fps: rates.slice(1), tracking: faces.length * 1000 / (performance.now() - start) };
    });
    console.log('Preview', preview);
    await page.click('#record-take');
    await page.waitForFunction(() => !document.querySelector('#finish-take').disabled);
    const stats = await page.evaluate(async duration => {
      const start = performance.now();
      faces.length = rates.length = 0;
      speak(duration);
      const waitUntil = t => new Promise(resolve => setTimeout(resolve, start + t * 1000 - performance.now()));
      const pose = document.querySelector('#pose');
      await waitUntil(2);
      pose.value = 'open';
      await waitUntil(4);
      pose.value = '';
      for (let t = 10; t <= duration; t += 10) {
        await waitUntil(t);
        console.log('take ' + t + 's ' + document.querySelector('#rate').textContent + ' faces=' + faces.length);
      }
      document.querySelector('#finish-take').click();
      const times = [start, ...faces, performance.now()];
      return { fps: rates.slice(1), tracking: faces.length * 1000 / (times.at(-1) - start),
        faces: faces.length, maxFaceGapMs: Math.max(...times.slice(1).map((t, i) => t - times[i])) };
    }, seconds);
    fs.writeFileSync(path.join(dir, 'rates.json'), JSON.stringify({ preview, recording: stats }));
    console.log('Recording', { ...stats, fps: [Math.min(...stats.fps), Math.max(...stats.fps)] });
    await page.waitForSelector('#take a');
    for (const link of await page.locator('#take a').all()) {
      const download = page.waitForEvent('download');
      await link.click();
      const file = await download;
      await file.saveAs(path.join(dir, file.suggestedFilename()));
    }
    await page.evaluate(async () => {
      const video = document.querySelector('#take video');
      await video.play();
      await new Promise(resolve => video.requestVideoFrameCallback(resolve));
      if (video.videoWidth !== 1280 || video.videoHeight !== 720) throw Error('Invalid movie');
      video.pause();
    });
    await page.click('#replay-take');
    await page.waitForFunction(() => document.querySelector('#media-status').textContent === 'Replaying converted voice.');
    await page.click('#stop-replay');
    assert.deepEqual(errors, []);
    assert(stats.faces > 0 && stats.maxFaceGapMs < 5000, 'Face inference stalled');
  } finally {
    await browser?.close();
    server.close();
  }
}

function analyze(dir) {
  const movie = path.join(dir, 'aha.webm'), flac = path.join(dir, 'aha.flac');
  const exec = (cmd, args) => run(cmd, ['-v', 'error', ...args], { maxBuffer: 128 * 1024 * 1024 });
  const probe = (file, stream, fields) => JSON.parse(exec('ffprobe', ['-select_streams', stream, '-show_entries', fields, '-of', 'json', file]));
  const { streams: [video], frames } = probe(movie, 'v:0', 'stream=width,height:frame=best_effort_timestamp_time');
  assert.equal(video.width, 1280);
  assert.equal(video.height, 720);
  const pts = frames.map(f => Number(f.best_effort_timestamp_time));
  assert(pts.at(-1) > seconds - 1 && pts.every((t, i) => !i || t > pts[i - 1]), 'Truncated or unordered video');
  // Learn the mouth pixels from the silent neutral and open preview poses.
  const pixels = exec('ffmpeg', ['-i', movie, '-an', '-vf', 'crop=192:432:544:72,scale=32:72,format=gray', '-fps_mode', 'passthrough', '-enc_time_base', '1:1000', '-f', 'rawvideo', '-']);
  const size = 32 * 72;
  assert.equal(pixels.length, size * pts.length);
  function average(start, end) {
    const mean = new Float64Array(size);
    let count = 0;
    pts.forEach((t, i) => {
      if (t < start || t > end) return;
      count++;
      for (let j = 0; j < size; j++) mean[j] += pixels[i * size + j];
    });
    assert(count > 0);
    return mean.map(n => n / count);
  }
  const closed = average(0.5, 1.5), open = average(2.5, 3.5);
  const mask = [...open.keys()].filter(j => Math.abs(open[j] - closed[j]) > 15);
  assert(mask.length >= 4, 'Mouth preview did not change visible pixels');
  const norm = mask.reduce((sum, j) => sum + (open[j] - closed[j]) ** 2, 0);
  const scores = pts.map((_, i) => mask.reduce((sum, j) => sum + (pixels[i * size + j] - closed[j]) * (open[j] - closed[j]), 0) / norm);
  // Group syllables after a full second of silence, independently of audio PTS.
  const mouth = [];
  let lastOpen = -Infinity;
  pts.forEach((t, i) => {
    if (t <= 5 || scores[i] < 0.2) return;
    if (t - lastOpen > 1) mouth.push(t);
    lastOpen = t;
  });
  // Match decoded audio samples to their container PTS, including gaps between packets.
  function audio(file) {
    const { streams: [stream], frames } = probe(file, 'a:0', 'stream=sample_rate,channels,bits_per_raw_sample:frame=best_effort_timestamp_time,nb_samples');
    const pcm = exec('ffmpeg', ['-i', file, '-vn', '-ac', '1', '-f', 's16le', '-']);
    const onsets = [];
    // Build both 10 ms speech envelopes on the playback timeline. Raw decoded
    // Opus concatenates packets across PTS gaps, unlike the FLAC timeline.
    const end = Number(frames.at(-1).best_effort_timestamp_time) + frames.at(-1).nb_samples / stream.sample_rate;
    const envelope = new Float64Array(Math.ceil(end * 100));
    let offset = 0, last = -Infinity;
    for (const frame of frames) {
      const start = Number(frame.best_effort_timestamp_time);
      for (let i = 0; i < frame.nb_samples; i++, offset += 2) {
        const sample = pcm.readInt16LE(offset);
        const t = start + i / stream.sample_rate;
        envelope[Math.floor(t * 100)] += sample ** 2;
        if (Math.abs(sample) < 1000) continue;
        if (t - last > 1) onsets.push(t);
        last = t;
      }
    }
    assert.equal(offset, pcm.length);
    return { onsets, offsets: onsets.map(t => Math.round(t * 100)), bytes: pcm.length, stream,
      duration: pcm.length / 2 / stream.sample_rate, envelope: envelope.map(Math.sqrt) };
  }
  const voice = audio(flac), mux = audio(movie);
  assert.equal(voice.stream.channels, 1);
  assert.equal(Number(voice.stream.bits_per_raw_sample), 16);
  // Keep the per-cue measurements even if a clock fell behind during capture.
  const flacBytes = fs.statSync(flac).size;
  assert(flacBytes < voice.bytes);
  // AudioContext time can fall behind the container clock under load. Match
  // by ordinal only if all three independent detectors found every phrase.
  const expected = seconds / 5 - 1;
  for (const times of [voice.onsets, mux.onsets, mouth]) assert.equal(times.length, expected, JSON.stringify(times));
  function similarity(index, shift) {
    let ab = 0, aa = 0, bb = 0;
    // The final cue can have less trailing silence as the source clock drifts.
    const length = Math.min(300, voice.envelope.length - voice.offsets[index],
      mux.envelope.length - mux.offsets[index] - shift);
    assert(length >= 100, 'Truncated cue');
    for (let i = 0; i < length; i++) {
      const a = voice.envelope[voice.offsets[index] + i];
      const b = mux.envelope[mux.offsets[index] + i + shift];
      ab += a * b; aa += a * a; bb += b * b;
    }
    return ab / Math.sqrt(aa * bb);
  }
  const correlations = voice.onsets.map((_, i) => Math.max(...[-2, -1, 0, 1, 2].map(d => similarity(i, d))));
  const events = mux.onsets.map((t, i) => ({ scheduled: 6000 + 5000 * i, webm: Math.round(t * 1000),
    flac: Math.round(voice.onsets[i] * 1000), mouth: Math.round(mouth[i] * 1000) }));
  fs.writeFileSync(path.join(dir, 'cues.json'), JSON.stringify(events, null, 2));
  function summary(values) {
    const quantile = (xs, p) => [...xs].sort((a, b) => a - b)[Math.ceil(xs.length * p) - 1];
    const n = Math.min(5, Math.floor(values.length / 2));
    const early = quantile(values.slice(0, n), 0.5), late = quantile(values.slice(-n), 0.5);
    return { early, late, drift: late - early, min: Math.min(...values), max: Math.max(...values), p95: quantile(values, 0.95) };
  }
  const mouthMs = summary(events.map(e => e.mouth - e.webm));
  const flacMs = summary(events.map(e => e.flac - e.webm));
  const mouthVsFlacMs = summary(events.map(e => e.mouth - e.flac));
  const frameMs = summary(pts.slice(1).map((t, i) => Math.round(1000 * (t - pts[i]))));
  const onsetMs = summary(events.map(e => Math.abs(e.mouth - e.webm)));
  console.log({ cues: events.length, minCorrelation: Math.min(...correlations), onsetMs, mouthMs, flacMs, mouthVsFlacMs, frameMs,
    fps: (pts.length - 1) / (pts.at(-1) - pts[0]), frames: pts.length,
    first: events[0], last: events.at(-1), videoEnd: pts.at(-1), flacSeconds: voice.duration,
    flacBytes, pcmBytes: voice.bytes, maskPixels: mask.length });
  assert(Math.abs(voice.duration - seconds) < 1, 'FLAC duration differs from wall time by over a second');
  assert(Math.min(...correlations) > 0.9, 'Decoded speech envelopes disagree');
  assert(onsetMs.p95 <= 80, 'Mouth onset outside 80 ms');
  for (const timing of [mouthMs, flacMs, mouthVsFlacMs]) {
    assert(Math.abs(timing.drift) < 100, 'Median drift reached 100 ms');
  }
  const rates = JSON.parse(fs.readFileSync(path.join(dir, 'rates.json')));
  for (const phase of Object.values(rates)) {
    assert(phase.fps.length && Math.min(...phase.fps) >= 30, 'Below 30 rendered FPS');
    assert(phase.tracking >= 15, 'Below 15 face updates per second');
  }
}

async function main() {
  const dir = process.env.TAKE || fs.mkdtempSync(path.join(os.tmpdir(), 'aha-sync-'));
  console.log('Take directory', dir);
  if (!process.env.TAKE) await record(dir);
  analyze(dir);
}
main().catch(error => { console.error(error); process.exitCode = 1; });
