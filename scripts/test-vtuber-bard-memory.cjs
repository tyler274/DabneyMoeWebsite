// Supply a long local recording. Only a streaming digest and a synthetic cue are generated.
const { chromium } = require('playwright-core');
const { createHash } = require('node:crypto');
const { createReadStream, readFileSync, statSync } = require('node:fs');
const assert = require('node:assert/strict');
const file = process.argv[2];
const url = process.env.STUDIO_URL || 'http://127.0.0.1:8178/vtuber/studio/';

async function run() {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || 'chromium',
    chromiumSandbox: true, args: ['--enable-gpu', '--enable-unsafe-swiftshader'] });
  try {
    const page = await browser.newPage();
    await page.goto(url);
    await page.selectOption('#mode', 'bard');
    await page.waitForFunction(() => document.querySelector('#state').textContent === 'Aha · 3D');
    const cdp = await browser.newBrowserCDPSession();
    const { processInfo } = await cdp.send('SystemInfo.getProcessInfo');
    const pids = processInfo.filter(p => p.type === 'renderer').map(p => p.id);
    assert.ok(pids.length);
    const rss = () => pids.reduce((sum, pid) => sum + Number(readFileSync(`/proc/${pid}/status`, 'utf8').match(/VmRSS:\s+(\d+)/)[1]), 0);
    const baseKiB = rss();
    let peakKiB = baseKiB;
    const timer = setInterval(() => { peakKiB = Math.max(peakKiB, rss()); }, 100);
    try {
      const start = performance.now();
      await page.setInputFiles('#book', file);
      await page.waitForFunction(() => !document.querySelector('#play-book').disabled);
      const readyMs = Math.round(performance.now() - start);
      const durationMs = await page.locator('audio').evaluate(a => Math.round(a.duration * 1000));
      const data = { version: 1, edition: 'study', durationMs, recordingSha256: hash.digest('hex'), cues: [
        { sourceId: 'a', sceneId: 'a', role: 'narrator', startMs: 0, endMs: durationMs, kind: 'source', uncertain: false, mood: 'neutral', intensity: 0 },
      ] };
      await page.setInputFiles('#cues', { name: 'performance.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(data)) });
      await page.click('#play-book');
      await page.waitForFunction(() => document.querySelector('audio').currentTime > .2);
      await page.waitForFunction(() => document.querySelector('#bard-status').textContent.startsWith('Verified study'), null, { timeout: 120000 });
      await page.locator('audio').evaluate(a => { a.currentTime = a.duration - 4; });
      await page.waitForFunction(() => { const a = document.querySelector('audio'); return !a.seeking && a.currentTime > a.duration - 3; });
      await page.click('#play-book');
      console.log({ fileBytes: statSync(file).size, durationMs, readyMs, rendererCount: pids.length, baseKiB, peakKiB, endKiB: rss() });
    } finally { clearInterval(timer); }
  } finally { await browser.close(); }
}
run().catch(error => { console.error(error); process.exitCode = 1; });
