// Optional Linux desktop acceptance: start a separate Voice Lab-style loopback
// and pass CONVERTED_WAV (a controlled MeanVC2 fixture). Never open default input.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { chromium } = require('playwright-core');
const url = new URL(process.env.STUDIO_URL || 'http://127.0.0.1:8178/vtuber/studio/');
assert(['localhost', '127.0.0.1'].includes(url.hostname));
assert(process.env.CONVERTED_WAV, 'Set CONVERTED_WAV to a synthetic test phrase');

async function verify() {
  const name = `nihilux_${process.pid}`;
  const route = spawn('pw-loopback', ['-n', name, '-c', '1', '-m', '[ MONO ]', '-l', '10',
    '-i', `media.class=Audio/Sink node.name=${name}_sink priority.session=1 node.description=${name}_input`,
    '-o', `media.class=Audio/Source node.name=${name} priority.session=1 node.description=${name}`], { stdio: 'inherit' });
  let browser, player;
  try {
    await once(route, 'spawn');
    browser = await chromium.launch({ executablePath: process.env.CHROMIUM, chromiumSandbox: true,
      args: ['--enable-gpu', '--disable-webgpu', '--mute-audio'] });
    const page = await browser.newPage({ serviceWorkers: 'block' });
    const violations = [];
    await page.context().route('**/*', r => {
      const req = r.request();
      if (req.method() === 'GET' && new URL(req.url()).origin === url.origin) return r.continue();
      violations.push(req.url()); return r.abort();
    });
    await page.addInitScript(label => {
      const devices = navigator.mediaDevices;
      const get = devices.getUserMedia.bind(devices);
      const enumerate = devices.enumerateDevices.bind(devices);
      devices.enumerateDevices = async () => (await enumerate()).filter(d => d.kind === 'audioinput' && d.label === label);
      devices.getUserMedia = async constraints => {
        const id = constraints.audio?.deviceId?.exact;
        const matches = await devices.enumerateDevices();
        if (constraints.video || !id || ['default', 'communications'].includes(id) ||
            !matches.some(d => d.deviceId === id)) throw Error('Refused non-fixture capture');
        const stream = await get(constraints);
        window.fixtureTrack = stream.getAudioTracks()[0];
        return stream;
      };
    }, name);
    await page.context().grantPermissions(['microphone'], { origin: url.origin });
    await page.goto(url.href);
    await page.waitForFunction(async () => (await navigator.mediaDevices.enumerateDevices()).length > 0);
    await page.click('#list-mics');
    await page.selectOption('#converted-mic', { label: name });
    await page.click('#connect-mic');
    await page.waitForFunction(() => !document.querySelector('#record-take').disabled);
    assert.equal(await page.isChecked('#monitor-mic'), false);
    assert.equal(await page.evaluate(() => fixtureTrack.label), name);
    await page.click('#record-take');
    await page.waitForFunction(() => !document.querySelector('#finish-take').disabled);
    player = spawn('pw-cat', ['-p', '--target', `${name}_sink`, '-P', 'node.dont-reconnect=true', process.env.CONVERTED_WAV],
      { stdio: 'inherit' });
    const [code] = await once(player, 'exit');
    assert.equal(code, 0);
    await page.click('#finish-take');
    await page.waitForFunction(() => !document.querySelector('#take').hidden && fixtureTrack.readyState === 'ended');
    const peaks = await page.evaluate(async () => {
      const audio = new AudioContext();
      const values = [];
      for (const link of document.querySelectorAll('#take a')) {
        const samples = await audio.decodeAudioData(await fetch(link.href).then(r => r.arrayBuffer()));
        values.push(samples.getChannelData(0).reduce((peak, x) => Math.max(peak, Math.abs(x)), 0));
      }
      await audio.close();
      return values;
    });
    assert(peaks.length === 2 && peaks.every(p => p > 0.05), 'Silent virtual microphone');
    assert.deepEqual(violations, []);
    console.log('PipeWire exact loopback selection, decoded peaks, mic release', name, peaks);
  } finally {
    player?.kill();
    await browser?.close();
    route.kill();
  }
}
verify().catch(error => { console.error(error); process.exitCode = 1; });
