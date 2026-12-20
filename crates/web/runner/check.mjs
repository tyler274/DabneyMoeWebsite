// Headed sandboxed Chromium. Arguments: VL3 private directory, VL2 origin, VL4 origin.
import {execFileSync} from 'node:child_process';
import {resolve} from 'node:path';
import assert from 'node:assert/strict';
import {mkdtemp, open, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
const [lab, baseline, origin] = process.argv.slice(2);
for (const site of [baseline, origin, process.env.DISABLED_ORIGIN].filter(Boolean)) {
  const url = new URL(site);
  assert(['localhost','127.0.0.1','[::1]'].includes(url.hostname) && site === url.origin,
    'Fault injection is restricted to local origins');
}
const {chromium} = await import(resolve(lab, 'node_modules/playwright-core/index.mjs'));
const browser = await chromium.launch({executablePath: execFileSync('which', ['chromium'], {encoding:'utf8'}).trim(),
  headless:false, chromiumSandbox:true, ignoreDefaultArgs:['--disable-dev-shm-usage']});
const dashboard = '/tools/voice-lab';
const sentence = 'Two silver bells rang across the quiet valley.';
const model = resolve(lab, 'weights/OmniVoice-GGUF/omnivoice-q8_0.gguf');
const requests = [], rejected = [];
const allowed = new Set(['local','page.js','worker.js','style.css','controller.wasm','audiocpp_cli.js','audiocpp_cli.wasm','target.wav']);
try {
  console.log('Chromium', browser.version());
  const ctx = await browser.newContext({serviceWorkers:'block'});
  await ctx.routeWebSocket('**/*', ws => { rejected.push('WebSocket'); ws.close(); });
  const page = await ctx.newPage();
  if (process.env.CHECK_ASR) await page.addInitScript(() => {
    const create = URL.createObjectURL.bind(URL);
    URL.createObjectURL = blob => {
      if (blob.type === 'audio/wav') window.testWav = blob;
      return create(blob);
    };
  });
  page.on('pageerror', e => console.error(e.message));
  page.on('console', m => { if (m.type() === 'error') console.error(m.text()); });
  let isolated = false;
  await ctx.route('**/*', route => {
    const req = route.request();
    const url = new URL(req.url());
    const path = url.pathname;
    const ok = req.method() === 'GET' && !req.postDataBuffer() && (isolated ?
      url.origin === origin && !url.search && path.startsWith(dashboard + '/') && allowed.has(path.slice(dashboard.length + 1)) :
      [origin, baseline, process.env.DISABLED_ORIGIN].includes(url.origin));
    if (!ok) { rejected.push([req.method(),path]); return route.abort(); }
    requests.push(path);
    return route.continue();
  });
  const recorded = async site => {
    requests.length = 0;
    const response = await page.goto(site + dashboard, {waitUntil:'networkidle'});
    assert.equal(response.headers()['cross-origin-opener-policy'], undefined);
    assert.equal(response.headers()['cross-origin-embedder-policy'], undefined);
    assert.equal(await page.evaluate(() => crossOriginIsolated), false);
    assert(!requests.some(path => /voice-lab\/|\.gguf|\.wav/.test(path)));
    console.log(site, 'before opt-in', requests);
    return requests.map(p => p.replace(/dabney\.[\w-]+\./,'dabney.')).sort();
  };
  const before = await recorded(baseline);
  if (process.env.DISABLED_ORIGIN) {
    const disabled = process.env.DISABLED_ORIGIN;
    assert.deepEqual(await recorded(disabled), before);
    assert.equal(await page.locator('a[href="/tools/voice-lab/local"]').count(), 0);
    await page.getByRole('button',{name:'Play A',exact:true}).click();
    await page.waitForFunction(() => document.querySelector('audio').currentTime > 0);
    await page.goto(disabled + dashboard + '/local');
    assert.match(await page.innerText('body'), /not installed/);
    assert.equal(await page.locator('button,script').count(), 0);
    console.log('Unconfigured deployment: no launch, recorded playback works, direct URL explains absence.');
  }
  const after = await recorded(origin);
  assert.deepEqual(after, before);
  for (const text of ['1.174 s','1.441 s','1.622 s','49 of 97 late · 0 underruns','Pair 3, order 2']) {
    assert((await page.textContent('body')).includes(text), text);
  }
  await page.getByRole('button',{name:'Play A',exact:true}).press('Enter');
  await page.getByRole('button',{name:'Play B',exact:true}).press('Enter');
  await page.waitForFunction(() => document.body.innerText.includes('Selected: B') && document.querySelector('audio').currentTime > 0);
  await page.getByRole('button',{name:'Reveal engines'}).click();
  await page.getByRole('button',{name:'Hide engines'}).waitFor();
  await page.locator('#listen select').last().selectOption('1');
  await page.getByRole('button',{name:'Reveal engines'}).waitFor();
  assert.equal(await page.locator('audio').count(), 1);
  await page.waitForLoadState('networkidle');
  requests.length = 0;
  isolated = true;
  const wait = async pattern => {
    await page.waitForFunction(re => new RegExp(re).test(document.querySelector('#status')?.textContent),pattern,{timeout:180000});
    const text = await page.innerText('#status');
    console.log(text);
    return text;
  };
  await page.getByText('Opt in and check this device').click();
  await page.waitForURL(origin + dashboard + '/local');
  assert.equal(await page.evaluate(() => crossOriginIsolated), true);
  assert.match(await wait('passed|available|required'), /passed/);
  const broken = await ctx.newPage();
  await broken.route('**/controller.wasm', route => route.fulfill({status:503}));
  await broken.goto(origin + dashboard + '/local');
  await broken.waitForFunction(() => document.querySelector('#status').textContent.includes('unavailable'));
  assert(await broken.isDisabled('#run'));
  assert(await broken.getByText('Back to recorded comparisons').isVisible());
  await broken.close();
  console.log('Controller load failure left recorded comparisons accessible.');
  console.log('Adapter', await page.evaluate(async () => {
    const {vendor, architecture} = (await navigator.gpu.requestAdapter()).info;
    return {vendor, architecture};
  }));
  // Simulated worker faults, using the real page and lifecycle WASM. Keep a
  // reference to the retired callbacks to emulate messages queued at termination.
  await page.evaluate(() => {
    window.realWorker = window.Worker;
    window.workers = [];
    window.Worker = class {
      constructor() { window.workers.push(this); }
      postMessage() { this.sent = (this.sent || 0) + 1; }
      terminate() { this.terminated = true; }
    };
  });
  await page.click('#run');
  await page.click('#cancel');
  await page.click('#run');
  assert(await page.evaluate(() => {
    const [old, active] = window.workers;
    for (const data of [{ready:true},{audio:new Uint8Array([1])},{error:'stale'}]) old.onmessage({data});
    active.onmessage({data:{ready:true}});
    active.onmessage({data:{ready:true}});
    const good = old.terminated && !old.sent && active.sent === 1 && !active.terminated;
    active.onmessageerror();
    return good && active.terminated;
  }));
  await wait('Worker message failed');
  await page.click('#run');
  await page.evaluate(() => {
    const active = window.workers.at(-1);
    active.onmessage({data:{ready:true}});
    active.onmessage({data:{audio:new Uint8Array([1,2])}});
  });
  await wait('No playable speech');
  await page.click('#run');
  await page.evaluate(() => {
    const active = window.workers.at(-1);
    const realDecode = OfflineAudioContext.prototype.decodeAudioData;
    OfflineAudioContext.prototype.decodeAudioData = () => new Promise(resolve => {
      window.resolveLate = () => resolve({duration:1, getChannelData:() => [0.1]});
    });
    active.onmessage({data:{ready:true}});
    active.onmessage({data:{audio:new Uint8Array([1,2]),wall:123}});
    OfflineAudioContext.prototype.decodeAudioData = realDecode;
  });
  await page.click('#cancel');
  await page.evaluate(() => { window.resolveLate(); window.Worker = window.realWorker; });
  assert.equal(await page.innerText('#status'), 'Cancelled.');
  assert.equal(await page.locator('audio').getAttribute('src'), null);
  assert(!requests.some(p => /audiocpp|target.wav/.test(p)));
  await page.fill('#prompt',sentence);
  await page.setInputFiles('#model',{name:'bad.gguf',mimeType:'application/octet-stream', buffer:Buffer.from('bad')});
  await page.click('#run');
  await wait('Wrong GGUF size');
  assert(!requests.some(p => p.includes('audiocpp')));
  // Sparse zeros exercise the real worker digest without copying any weights.
  const temp = await mkdtemp(resolve(tmpdir(), 'voice-invalid-'));
  try {
    const path = resolve(temp, 'invalid.gguf');
    const bad = await open(path, 'wx', 0o600);
    try { await bad.truncate(1350296096); } finally { await bad.close(); }
    await page.setInputFiles('#model', path);
    await page.click('#run');
    await wait('Wrong GGUF checksum');
    assert(!requests.some(p => p.includes('audiocpp')));
  } finally { await rm(temp, {recursive:true}); }
  await page.setInputFiles('#model', model);
  await page.click('#run');
  await wait('Checking model SHA');
  await page.click('#cancel');
  await wait('Cancelled');
  const runtime = ctx.waitForEvent('response', r => r.url().endsWith('/audiocpp_cli.wasm'));
  await page.click('#run');
  await (await runtime).finished();
  await ctx.setOffline(true);
  assert.match(await wait('Browser Q8_0|failed|unavailable|could not|Could not|No |Wrong'), /Browser Q8_0/);
  for (let i=0; i<2; i++) {
    await page.evaluate(async () => { const a = document.querySelector('audio'); a.currentTime = 0; await a.play(); });
    await page.waitForFunction(() => document.querySelector('audio').ended);
  }
  // Test-only local export for offline ASR. The runner itself never writes a file.
  if (process.env.CHECK_ASR) {
    const wav = await page.evaluate(async () => {
      return Array.from(new Uint8Array(await window.testWav.arrayBuffer()));
    });
    await writeFile('target/voice-proof.wav', Buffer.from(wav), {mode:0o600});
  }
  console.log('Offline replay passed twice.');
  await ctx.setOffline(false);
  await page.click('#clear');
  await wait('Device checks passed');
  assert(await page.evaluate(() => !document.querySelector('audio').hasAttribute('src') &&
    !document.querySelector('#model').files.length && !document.querySelector('#prompt').value));
  console.log('runner GETs',requests,'rejected',rejected);
  assert.deepEqual(rejected,[]);
  isolated = false;
  await page.getByText('Back to recorded comparisons').click();
  await page.waitForLoadState('networkidle');
  await page.getByRole('button',{name:'Play A',exact:true}).click();
  await page.waitForFunction(() => document.querySelector('audio').currentTime > 0);
  console.log('Recorded playback passed');
  const unsupported = await chromium.launch({executablePath:execFileSync('which',['chromium'],{encoding:'utf8'}).trim(),
    chromiumSandbox:true, headless:false, args:['--disable-gpu','--disable-software-rasterizer']});
  try {
    const tab = await unsupported.newPage();
    await tab.goto(origin + dashboard + '/local');
    await tab.waitForFunction(() => /required|unavailable/.test(document.querySelector('#status').textContent));
    assert(await tab.isDisabled('#run'));
    console.log('Unsupported:',await tab.innerText('#status'));
  } finally { await unsupported.close(); }
} finally { await browser.close(); }
