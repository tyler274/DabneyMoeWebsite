// nix develop --command node scripts/test-vtuber-media.cjs
// Requires playwright-core on NODE_PATH and Chromium on PATH or CHROMIUM.
const { chromium } = require('playwright-core');
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const server = http.createServer((req, res) => {
  assert.equal(req.method, 'GET');
  if (req.url === '/') {
    res.setHeader('Content-Type', 'text/html');
    return res.end('<link rel="icon" href="data:,"><section></section><canvas width="1280" height="720"></canvas>');
  }
  if (!/^\/[\w.-]+\.(js|wasm)$/.test(req.url)) return res.writeHead(404).end();
  res.setHeader('Content-Type', req.url.endsWith('.wasm') ? 'application/wasm' : 'text/javascript');
  const dir = ['/renderer.js', '/renderer_bg.wasm'].includes(req.url) ? '' : 'media';
  fs.createReadStream(path.join(__dirname, '../public/vtuber/studio', dir, req.url)).pipe(res);
});

async function test() {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || 'chromium',
    args: ['--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'] });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    page.on('console', msg => console.log(msg.text()));
    await page.goto(`http://127.0.0.1:${server.address().port}`);
    await page.evaluate(async () => {
      const pcm = Float32Array.from({ length: 48017 }, (_, i) => Math.round(Math.sin(i / 17) * 31000) / 32768);
      function run(start, frames) {
        return new Promise((resolve, reject) => {
          const w = new Worker('/flac-worker.js');
          const timer = setTimeout(() => reject(Error('Codec timed out')), 10000);
          w.onerror = e => reject(Error(e.message));
          w.onmessage = ({ data }) => {
            if (data.ready && frames) {
              for (const frame of frames) w.postMessage({ frame }, [frame]);
              w.postMessage({ finish: true });
            } else if (data.ready) w.postMessage(start);
            else if (data.started) {
              w.postMessage({ pcm });
              w.postMessage({ finish: true });
            } else {
              clearTimeout(timer);
              w.terminate();
              resolve(data);
            }
          };
        });
      }
      const { audio, samples } = await run({ rate: 48000 });
      const bytes = new Uint8Array(await audio.arrayBuffer());
      if (audio.size >= pcm.length * 2 || String.fromCharCode(...bytes.slice(0, 4)) !== 'fLaC') throw Error('Not compressed FLAC');
      const { output } = await run({ bytes, samples });
      if (output.length !== pcm.length || !output.every((x, i) => x === pcm[i])) throw Error('PCM mismatch');
      console.log('FLAC lossless roundtrip passed');

      // Source clock starts at an arbitrary offset. A 400 ms outage separates
      // the two phrases, with small delivery jitter inside each phrase.
      const frames = [0, 11, 420, 429].map((ms, i) => new AudioData({
        timestamp: 123456789 + ms * 1000, sampleRate: 44100, numberOfChannels: 1,
        numberOfFrames: 441, format: 'f32-planar', data: pcm.slice(i * 441, (i + 1) * 441),
      }));
      const take = await run(null, frames);
      const encoded = new Uint8Array(await take.audio.arrayBuffer());
      const { output: decoded } = await run({ bytes: encoded, samples: take.samples });
      const expected = new Float32Array(19404);
      expected.set(pcm.subarray(0, 882));
      expected.set(pcm.subarray(882, 1764), 18522);
      if (take.rate !== 44100 || decoded.length !== expected.length || !decoded.every((x, i) => x === expected[i])) {
        throw Error('FLAC changed speech samples or misplaced the source gap');
      }
      console.log('Timestamped FLAC gap and exact samples passed');
    });
    await page.evaluate(async () => {
      await (await import('/renderer.js')).default();
      const { mount } = await import('/media.js');
      const canvas = document.querySelector('canvas'), ctx = canvas.getContext('2d');
      const synth = new AudioContext();
      const gain = synth.createGain(), tone = synth.createOscillator();
      gain.gain.value = 0;
      tone.connect(gain);
      tone.start();
      let calls = 0;
      const deviceId = 'virtual', label = 'nihilux_123';
      window.audioChanges = [];
      document.addEventListener('studio-audio-change', () => audioChanges.push(window.studio.getAudioStream()?.id ?? null));
      navigator.mediaDevices.enumerateDevices = async () => window.hiddenNames ? [] : [
        { kind: 'audioinput', deviceId: 'default', label: 'Default' },
        { kind: 'audioinput', deviceId: 'communications', label: 'Calls' },
        { kind: 'audioinput', deviceId: 'loop', label: 'Dabney VTuber Mic' },
        { kind: 'audioinput', deviceId: 'raw', label: 'Synthetic mic' }, { kind: 'audioinput', deviceId, label }];
      navigator.mediaDevices.getUserMedia = async ({ audio }) => {
        if (audio === true || audio.deviceId.exact !== (window.callTest ? 'raw' : deviceId)) throw Error('Raw fallback');
        if (window.denied) throw new DOMException('Denied', 'NotAllowedError');
        calls++;
        const dest = synth.createMediaStreamDestination();
        gain.connect(dest);
        const [track] = dest.stream.getAudioTracks();
        Object.defineProperty(track, 'label', { value: window.callTest ? 'Synthetic mic' : label });
        track.getSettings = () => ({ deviceId: window.wrong ? 'raw' : audio.deviceId.exact });
        window.track = track;
        return dest.stream;
      };
      const studio = mount(document.querySelector('section'), canvas, msg => { window.statusText = msg; console.log(msg); });
      if (calls) throw Error('Device access on mount');
      function draw(now) {
        window.pose = studio.sample(now);
        ctx.fillStyle = pose.open > 0.1 ? 'red' : 'blue';
        ctx.fillRect(0, 0, 1280, 720);
        requestAnimationFrame(draw);
      }
      requestAnimationFrame(draw);
      Object.assign(window, { studio, gain, tone });
    });
    const click = id => page.click('#' + id, { timeout: 6000 });
    const until = check => page.waitForFunction(check, null, { timeout: 7000 });
    async function connect() {
      await click('list-mics');
      assert.equal(await page.locator('option').count(), 2);
      await page.selectOption('select', 'virtual');
      await click('connect-mic');
      assert.equal(await page.isChecked('#monitor-mic'), false);
    }
    await page.evaluate(() => { window.denied = true; });
    await connect();
    await until(() => statusText.includes('Denied'));
    assert.equal(await page.isDisabled('#record-take'), true);
    await page.evaluate(() => { window.denied = false; window.wrong = true; });
    await connect();
    await until(() => track.readyState === 'ended');
    assert.equal(await page.isDisabled('#record-take'), true);
    await page.evaluate(() => { window.wrong = false; });
    await connect();
    await page.evaluate(() => {
      window.originalWorker = Worker;
      window.Worker = class {
        constructor() { setTimeout(() => this.onerror({ message: 'Codec fault' }), 10); }
        terminate() { window.faultTerminated = true; }
      };
    });
    await click('record-take');
    await until(() => statusText === 'Codec fault' && window.faultTerminated && !document.querySelector('#record-take').disabled);
    await page.evaluate(() => { window.Worker = originalWorker; });
    await click('disconnect-mic');
    await until(() => track.readyState === 'ended');
    for (const [loss, fallback] of [[false, false], [true, false], [false, true]]) {
      if (fallback) await page.evaluate(() => { window.MediaStreamTrackProcessor = undefined; });
      await connect();
      await click('monitor-mic');
      assert.equal(await page.isChecked('#monitor-mic'), true);
      await click('monitor-mic');
      await click('record-take');
      await until(() => !document.querySelector('#finish-take').disabled);
      await until(() => !pose.active);
      await page.evaluate(() => { gain.gain.value = 0.2; });
      await until(() => pose.active && pose.open > 0.5 && pose.form < -0.3);
      if (!loss) await page.evaluate(async () => {
        // Let both MediaRecorder and the worklet receive the first tone.
        // The mouth analyser can react before a single capture packet arrives.
        await new Promise(resolve => setTimeout(resolve, 300));
        // Force a discontinuity in the actual selected track, not the renderer.
        await gain.context.suspend();
        // The source bridge can drain queued packets for several render
        // quanta after suspend. Require the same decoded 350 ms silence.
        await new Promise(resolve => setTimeout(resolve, 650));
        await gain.context.resume();
      });
      await page.evaluate(() => { tone.frequency.value = 2000; });
      await until(() => pose.form > 0.3);
      await page.waitForTimeout(700);
      await page.evaluate(() => { gain.gain.value = 0; tone.frequency.value = 440; });
      await until(() => !pose.active);
      if (loss) await page.evaluate(() => { track.stop(); track.dispatchEvent(new Event('ended')); });
      else {
        await page.evaluate(() => gain.context.suspend());
        await page.waitForTimeout(500);
        await click('finish-take');
        await page.evaluate(() => gain.context.resume());
      }
      await until(() => !document.querySelector('video').hidden && track.readyState === 'ended' && document.querySelector('video').readyState >= 1);
      await page.evaluate(async loss => {
        const video = document.querySelector('video');
        await video.play();
        if (video.videoWidth !== 1280 || video.videoHeight !== 720) throw Error('Unexpected canvas dimensions');
        const audio = await fetch(video.src).then(r => r.arrayBuffer());
        const context = new AudioContext();
        const decoded = await context.decodeAudioData(audio);
        const flac = await fetch(document.querySelector('a').href).then(r => r.arrayBuffer());
        const voice = await context.decodeAudioData(flac);
        for (const file of [decoded, voice]) {
          if (!file.getChannelData(0).some(x => x > 0.05)) throw Error('Take has no audible voice');
        }
        if (!loss) {
          const samples = voice.getChannelData(0);
          let last = -1, gap = 0;
          for (let i = 0; i < samples.length; i++) {
            if (Math.abs(samples[i]) < 0.05) continue;
            if (last >= 0) gap = Math.max(gap, i - last);
            last = i;
          }
          if (gap / voice.sampleRate < 0.35) throw Error('Missing microphone interruption between tones');
          if ((samples.length - last) / voice.sampleRate < 0.45) throw Error('Recording ended before Stop');
          console.log('Decoded movie and FLAC durations (s)', decoded.duration, voice.duration);
          if (Math.abs(decoded.duration - voice.duration) > 0.15) throw Error('Audio tracks have different durations');
        }
        const pixel = document.createElement('canvas').getContext('2d');
        while (!video.ended) {
          pixel.drawImage(video, 0, 0);
          if (pixel.getImageData(0, 0, 1, 1).data[0] > 200) break;
          await new Promise(requestAnimationFrame);
        }
        if (video.ended) throw Error('Missing speech-driven canvas frame');
        await context.close();
        video.pause();
      }, loss);
      await click('replay-take');
      await until(() => pose.active && pose.open > 0.5);
      await click('stop-replay');
      await until(() => !pose.active);
    }
    await page.evaluate(() => { window.callTest = true; window.hiddenNames = true; audioChanges.length = 0; });
    await click('call-route');
    await click('list-mics');
    await until(() => !document.querySelector('#allow-labels').hidden);
    await page.evaluate(() => { window.hiddenNames = false; });
    await click('list-mics');
    assert.deepEqual(await page.locator('option').evaluateAll(options => options.map(o => o.value)), ['', 'raw']);
    await page.selectOption('#converted-mic', 'raw');
    await click('connect-mic');
    await until(() => studio.getAudioStream()?.getAudioTracks()[0] === track);
    assert.equal(await page.isDisabled('#converted-route'), true);
    assert.equal(await page.isDisabled('#record-take'), true);
    await page.evaluate(() => {
      const button = document.querySelector('#record-take');
      button.disabled = false;
      button.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      button.disabled = true;
      if (document.querySelector('#take-state').value === 'Starting') throw Error('Consent bypass');
      gain.gain.value = 0.25;
    });
    await until(() => pose.open > 0.5);
    await click('record-consent');
    await click('record-take');
    await until(() => statusText.includes('Recording unconverted'));
    await page.waitForTimeout(600);
    await click('finish-take');
    await until(() => statusText.includes('take ready') && !studio.getAudioStream());
    assert.equal(await page.isChecked('#record-consent'), false);
    await click('replay-take');
    await until(() => pose.active && statusText.includes('Replaying unconverted') && !studio.getAudioStream());
    await click('stop-replay');
    assert.equal(await page.evaluate(() => audioChanges.length === 2 && !!audioChanges[0] && audioChanges[1] === null), true);
    await click('connect-mic');
    await until(() => !!studio.getAudioStream());
    assert.equal(await page.isDisabled('#record-take'), true);
    await click('disconnect-mic');
    await click('converted-route');
    await page.evaluate(() => { window.callTest = false; });
    await connect();
    await click('record-take');
    await until(() => !document.querySelector('#finish-take').disabled);
    await page.evaluate(() => { studio.destroy(); });
    await until(() => track.readyState === 'ended' && !pose.active && !document.querySelector('section').childElementCount);
    assert.deepEqual(errors, []);
    console.log('Synthetic media lifecycle passed');
  } finally { await browser.close(); }
}
server.listen(0, '127.0.0.1', () => test().finally(() => server.close()));
