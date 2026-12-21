// Serve the local speech page and require the device check to leave its default status.
// Arguments: playwright-core directory, chromium executable.
import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {dirname, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const [playwrightDir, chromiumPath] = process.argv.slice(2);
assert(playwrightDir && chromiumPath, 'usage: boot-check.mjs <playwright-core dir> <chromium>');

const root = dirname(fileURLToPath(import.meta.url));
const files = {
  '/tools/voice-lab/local': ['index.html', 'text/html; charset=utf-8'],
  '/tools/voice-lab/page.js': ['page.js', 'text/javascript'],
  '/tools/voice-lab/worker.js': ['worker.js', 'text/javascript'],
  '/tools/voice-lab/style.css': ['style.css', 'text/css'],
  '/tools/voice-lab/controller.wasm': ['runtime/controller.wasm', 'application/wasm'],
};

const headers = {
  'cross-origin-opener-policy': 'same-origin',
  'cross-origin-embedder-policy': 'require-corp',
  'cross-origin-resource-policy': 'same-origin',
  'content-security-policy':
    "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self' blob:; connect-src 'self'; media-src blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  'cache-control': 'no-store',
};

function omitPageJs(html) {
  return html.replace(/<script defer src="page\.js"[^>]*><\/script>/, '');
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1');
  const delayed = url.searchParams.get('delay') === '1';
  const spec = files[url.pathname];
  if (!spec) {
    res.writeHead(404, headers);
    res.end();
    return;
  }
  const [name, mime] = spec;
  let body = await readFile(resolve(root, name));
  if (url.pathname === '/tools/voice-lab/local' && delayed) {
    body = Buffer.from(omitPageJs(body.toString('utf8')));
  }
  res.writeHead(200, {...headers, 'content-type': mime});
  res.end(body);
});

await new Promise(resolveListen => server.listen(0, '127.0.0.1', resolveListen));
const {port} = server.address();
const origin = `http://127.0.0.1:${port}`;

const {chromium} = await import(resolve(playwrightDir, 'index.mjs'));
const browser = await chromium.launch({
  executablePath: chromiumPath,
  headless: true,
  args: ['--no-sandbox', '--disable-dev-shm-usage'],
});

async function statusAfterLoad(path) {
  const page = await browser.newPage();
  const requests = [];
  page.on('request', req => requests.push(new URL(req.url()).pathname));
  await page.goto(origin + path, {waitUntil: 'load'});
  if (path.includes('delay=1')) {
    await page.addScriptTag({url: origin + '/tools/voice-lab/page.js'});
  }
  await page.waitForFunction(
    () => {
      const text = document.querySelector('#status')?.textContent || '';
      return text && text !== 'Checking this device...';
    },
    null,
    {timeout: 8000},
  ).catch(() => {});
  const status = await page.innerText('#status');
  await page.close();
  return {status, requests};
}

try {
  for (const path of ['/tools/voice-lab/local', '/tools/voice-lab/local?delay=1']) {
    const {status, requests} = await statusAfterLoad(path);
    console.log(path, status);
    assert.notEqual(status, 'Checking this device...', path);
    assert(
      requests.includes('/tools/voice-lab/controller.wasm'),
      `${path} never requested controller.wasm`,
    );
  }
} finally {
  await browser.close();
  server.close();
}
