// Executed by src-tauri/tests/studio_sync.rs in a webview without native IPC.
const check = (ok, message) => { if (!ok) throw Error(message); };
const tick = () => new Promise(resolve => setTimeout(resolve, 0));
const image = `assets/${'a'.repeat(64)}.png`;
const avatar = `assets/${'b'.repeat(64)}.glb`;
const root = document.querySelector('main');
const button = name => [...root.querySelectorAll('button')].find(b => b.textContent === name);
async function click(name) {
  const control = button(name);
  check(control && !control.matches(':disabled'), `Missing or disabled: ${name}`);
  control.click();
  await tick();
}
async function test() {
  const { default: init, mountDesktop } = await import('./renderer.js');
  await init();
  const requests = [], loaded = [], messages = [];
  let finish, picker = 'ok';
  window.__TAURI__ = { core: { invoke: async (name, { request }) => {
    if (name === 'studio_loopbacks') return [];
    check(name === 'studio_sync', name);
    requests.push(request);
    if (request.action === 'choose') {
      if (picker === 'error') throw Error('Invalid clone');
      if (picker === 'cancel') return {message: 'Cancelled'};
      return {remote: 'git@github.com:tyler274/example.git', branch: 'main', message: 'Ready'};
    }
    if (request.action.startsWith('preview')) return {
      ticket: 3, changes: [{path: 'project.json', before: 30, after: 53}],
      conflict: request.action === 'previewPull', hasFolder: true, message: 'Review',
    };
    if (request.action === 'pull') return new Promise(resolve => { finish = resolve; });
    return { message: 'Done' };
  } } };
  const project = {
    version: 1, current: 0, smoothing: 0, transition: 'cut', hotkeys: {},
    avatar: {id: 'model', kind: 'glb', asset: avatar, state: null},
    scenes: [{name: 'Demo', x: 0, y: 0, zoom: 1, background: 'image', color: '#123456', image,
      props: [{name: 'Copy', asset: image, x: 0, y: 0, scale: 1, rotation: 0, opacity: 1, visible: true, behind: false}]}],
  };
  const panel = mountDesktop(root, {getAudioStream: () => null, getProject: () => project,
    loadProject: value => loaded.push(value), report: message => messages.push(message)});
  await tick();
  check(!requests.length && !button('Fetch'), 'Sync before clone selection');
  await click('Choose clone');
  await click('Fetch');
  check(JSON.stringify(requests) === '[{"action":"choose"},{"action":"fetch"}]', 'Implicit project upload');
  await click('Preview push');
  check(requests.at(-1).assets.length === 0 && requests.at(-1).project.version === 1, 'Default consent');
  const boxes = root.querySelectorAll('#studio-sync input');
  check(boxes.length === 2, 'Unique project asset list');
  boxes[0].click();
  await tick();
  check(!button('Commit and push'), 'Stale preview');
  await click('Preview push');
  check(requests.at(-1).assets.join() === image, 'Per-file opt-in');
  const preview = root.querySelector('.sync-review').textContent;
  check(preview.includes('project.json') && preview.includes('30 to 53 bytes') && preview.includes('example.git · main'), 'Incomplete preview');
  await click('Cancel');
  check(requests.length === 4 && !button('Commit and push'), 'Cancellation');
  await click('Preview push');
  await click('Commit and push');
  check(requests.at(-1).action === 'push' && requests.at(-1).ticket === 3 && !button('Commit and push'), 'One-shot confirmation');
  await click('Preview push');
  check(!requests.at(-1).assets.length, 'Reused consent');
  for (const outcome of ['cancel', 'error']) {
    root.querySelector('#studio-sync input').click();
    await click('Preview push');
    picker = outcome;
    await click('Choose clone');
    check(!button('Fetch') && !button('Commit and push') && !root.textContent.includes('example.git'), `Stale target after ${outcome}`);
    picker = 'ok';
    await click('Choose clone');
    await click('Preview push');
    check(!requests.at(-1).assets.length, `Consent survived ${outcome}`);
  }
  for (const mode of ['normal', 'edited', 'closed']) {
    await click('Preview pull');
    check(!button('Pull') && button('Keep folder') && button('Keep studio'), 'Implicit resolution');
    await click('Use remote');
    const pull = requests.at(-1);
    check(pull.action === 'pull' && pull.resolution === 'remote' && pull.ticket === 3, 'Missing pull choice');
    if (mode === 'edited') project.scenes[0].name = 'Keep';
    if (mode === 'closed') panel.destroy();
    finish({project, copies: 'studio-conflict-123', message: 'Pulled'});
    await tick();
    check(loaded.length === 1, `Unexpected replacement: ${mode}`);
    if (mode !== 'closed') check(messages.at(-1).includes('studio-conflict-123'), 'Missing backup path');
    if (mode === 'edited') check(messages.at(-1).includes('not replaced'), 'Silent stale edit');
  }
  check(!root.childElementCount, 'Teardown leaked UI');
}
test().then(() => { document.title = 'PASS'; }, e => { document.title = `FAIL: ${e}`; });
