"""Run the packaged Linux binary under WebKitWebDriver with the bard-scene.py fixtures."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
from urllib.request import Request, urlopen
from urllib.error import HTTPError, URLError

root = Path(sys.argv[1] if len(sys.argv) > 1 else 'target/bard-scene').resolve()
binary = Path(os.environ.get('DABNEY_APP', 'target/release/dabney-app')).resolve(strict=True)
base = 'http://127.0.0.1:19448'


def request(route, payload=None, method=None):
    body = None if payload is None else json.dumps(payload).encode()
    req = Request(base + route, data=body, method=method, headers={'Content-Type': 'application/json'})
    try:
        with urlopen(req, timeout=30) as response:
            return json.load(response)['value']
    except HTTPError as error:
        raise RuntimeError(error.read().decode()) from error


def wait_for(read):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if result := read():
            return result
        time.sleep(.1)
    raise TimeoutError('Studio did not reach expected state')


def test():
    global base
    session = request('/session', {'capabilities': {'alwaysMatch': {
        'webkitgtk:browserOptions': {'binary': str(binary), 'args': []},
    }}})
    base += '/session/' + session['sessionId']
    print(session['capabilities'])

    def js(code):
        return request('/execute/sync', {'script': code, 'args': []})

    def element(selector):
        result = request('/element', {'using': 'css selector', 'value': selector})
        return '/element/' + next(iter(result.values()))

    def click(selector):
        if selector == '#play-book':
            request(element(selector) + '/value', {'text': ' '})
        else:
            request(element(selector) + '/click', {})

    def choose(selector, name):
        request(element(selector) + '/value', {'text': str(root / name)})

    try:
        link = 'a[href="/vtuber/studio/index.html"]'
        wait_for(lambda: js(f"return !!document.querySelector('{link}')"))
        click(link)
        wait_for(lambda: js("return !!document.querySelector('#mode')?.onchange"))
        print('Opened', request('/url'))
        assert request('/url').startswith('tauri://localhost/vtuber/studio/')
        js('''window.requests = 0; window.events = [];
              for (const event of ['canplay','playing','play','pause','waiting','error','seeking','seeked','ended']) {
                  document.querySelector('audio').addEventListener(event, e => window.events.push([event, e.target.currentTime, e.target.readyState]));
              }
              if (navigator.mediaDevices) navigator.mediaDevices.getUserMedia = async () => {
                  window.requests++; throw new DOMException('Denied', 'NotAllowedError');
              };
              const mode = document.querySelector('#mode');
              mode.value = 'bard'; mode.dispatchEvent(new Event('change'));''')
        wait_for(lambda: js("return !document.querySelector('#bard').hidden"))
        js('''import('./renderer.js').then(({ Studio }) => {
            const original = Studio.prototype.frame;
            window.poses = [];
            Studio.prototype.frame = function(now, face, speech, zoom) {
                const ok = original.call(this, now, face, speech, zoom);
                if (ok) window.poses.push([document.querySelector('audio').currentTime, face.yaw, speech.open]);
                return ok;
            };
        });''')
        wait_for(lambda: js("return !!window.poses?.length"))
        for suffix in ('m4b', 'wav'):
            choose('#book', 'scene.' + suffix)
            wait_for(lambda: js("return !document.querySelector('#play-book').disabled || document.querySelector('#bard-status').textContent.includes('Cannot play')"))
            print(suffix, js("return [document.querySelector('#bard-status').textContent,document.querySelector('#state').textContent,document.querySelector('audio').duration]"))
            if js("return document.querySelector('#play-book').disabled"):
                assert suffix == 'm4b', 'WAV fallback failed'
                continue
            choose('#cues', suffix + '.performance.json')
            wait_for(lambda: js("return !document.querySelector('#bard-status').textContent.includes('Checking')"))
            status = js("return document.querySelector('#bard-status').textContent")
            print(status)
            assert status.startswith('Verified faithful')
            js('window.poses = []')
            click('#play-book')
            wait_for(lambda: js("return document.querySelector('audio').currentTime > .4"))
            click('#play-book')
            assert js("return document.querySelector('audio').paused")
            js('''const speed = document.querySelector('#book-speed'), position = document.querySelector('#book-position');
                  speed.value = '1.5'; speed.dispatchEvent(new Event('change'));
                  position.value = '4'; position.dispatchEvent(new Event('input'));''')
            wait_for(lambda: js("return Math.abs(document.querySelector('audio').currentTime - 4) < .05"))
            assert js("return document.querySelector('audio').playbackRate") == 1.5
            click('#play-book')
            wait_for(lambda: js("return document.querySelector('audio').currentTime > 6.4"))
            click('#play-book')
            print('Rendered samples', js('return window.poses.filter((_,i) => i%10 === 0)'))
            assert js('return window.poses.some(([t, yaw]) => t >= 4 && t < 5.55 && yaw < 0)')
            assert js('return window.poses.some(([t, yaw]) => t > 5.9 && yaw > 0)')
            assert js('return window.poses.some(([, , open]) => open > .01)')
            print('Playback and seek passed', js("return [document.querySelector('#state').textContent,document.querySelector('#rate').textContent,document.querySelector('#play-status').textContent]"))
        wait_for(lambda: js("return !document.querySelector('#set').disabled"))
        js('''const set = document.querySelector('#set');
              set.value = 'night'; set.dispatchEvent(new Event('change'));''')
        wait_for(lambda: js('''const show = document.querySelector('#show');
            if (show.hidden) return false;
            const ctx = show.getContext('2d');
            return ctx.getImageData(1100,145,1,1).data[0] > 160 &&
                ctx.getImageData(400,0,480,720).data.some((v,i) => i % 4 === 0 && v > 150);'''))
        assert js("return document.querySelector('#record-show').disabled")
        choose('#music', 'scene.wav')
        request(element('#rights') + '/value', {'text': ' '})
        assert js("return document.querySelector('#rights').checked")
        click('#play-book')
        wait_for(lambda: js("return !document.querySelector('#record-show').disabled"))
        request(element('#record-show') + '/value', {'text': ' '})
        if js("return !document.querySelector('#stop-show').disabled"):
            started = time.monotonic()
            wait_for(lambda: time.monotonic() - started > 3 and js("return !document.querySelector('#narration').paused"))
            click('#play-book')
            wait_for(lambda: js("return document.querySelector('#show-status').textContent !== 'Recording the local scene and audio mix.'"))
            print('Desktop clip:', js("return document.querySelector('#show-status').textContent"))
            assert js("return !document.querySelector('#clip').hidden")
            wait_for(lambda: js("return document.querySelector('#review-show').videoWidth === 1280"))
            js("const v = document.querySelector('#review-show'); v.muted = true; v.play();")
            wait_for(lambda: js("return document.querySelector('#review-show').currentTime > .1"))
        else:
            print('Desktop capture unsupported:', js("return document.querySelector('#show-status').textContent"))
            click('#play-book')
        assert js('return window.requests') == 0
        assert not js("return performance.getEntriesByType('resource').filter(r => /^https?:/.test(r.name)).length")
    finally:
        print(js("return [window.events, document.querySelector('audio')?.currentTime, ...['state', 'play-status', 'bard-status', 'show-status'].map(id => document.getElementById(id)?.textContent)]"))
        request('', method='DELETE')


with TemporaryDirectory(dir='target') as profile:
    home = Path(profile).resolve()
    os.environ.update(TAURI_WEBVIEW_AUTOMATION='true', HOME=str(home), XDG_CONFIG_HOME=str(home / 'config'),
                      XDG_CACHE_HOME=str(home / 'cache'), XDG_DATA_HOME=str(home / 'data'), GDK_BACKEND='x11')
    server = subprocess.Popen(['Xvfb', '-displayfd', '1', '-screen', '0', '1280x900x24', '-nolisten', 'tcp'], stdout=subprocess.PIPE)
    try:
        os.environ['DISPLAY'] = ':' + server.stdout.readline().decode().strip()
        driver = subprocess.Popen(['WebKitWebDriver', '--port=19448'])
        try:
            def ready():
                if driver.poll() is not None:
                    raise RuntimeError('WebKitWebDriver failed to start')
                try:
                    return request('/status')['ready']
                except URLError:
                    return False
            wait_for(ready)
            test()
        finally:
            driver.terminate()
            driver.wait()
    finally:
        server.terminate()
        server.wait()
