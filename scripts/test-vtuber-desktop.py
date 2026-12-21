"""Linux synthetic smoke check. From the repo root after cargo build -p dabney-app:
   nix develop --command python scripts/test-vtuber-desktop.py
Use --webview --manual-glb for bundled Aha, or --webview with --private-zip
or --private-vrm and an absolute path to an authorized local export outside the checkout.
No session manager, real camera, microphone, desktop, or user configuration.
"""
import argparse
import contextlib
import json
import os
from pathlib import Path
import selectors
import signal
import subprocess as sp
import tempfile
import time


@contextlib.contextmanager
def child(args, env, **kwargs):
    process = sp.Popen(args, env=env, start_new_session=True, **kwargs)
    try:
        yield process
    finally:
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=4)
            except sp.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()


def environment(tmp):
    env = {k: os.environ[k] for k in ('PATH', 'LD_LIBRARY_PATH', 'XDG_DATA_DIRS',
            'GIO_EXTRA_MODULES', 'GSETTINGS_SCHEMA_DIR', 'PKG_CONFIG_PATH',
            'GST_PLUGIN_SYSTEM_PATH_1_0', 'GST_PLUGIN_SYSTEM_PATH', 'GST_PLUGIN_PATH',
            'GST_PLUGIN_PATH_1_0', 'FONTCONFIG_FILE', 'NIX_CFLAGS_COMPILE', 'NIX_LDFLAGS') if k in os.environ}
    env.update(HOME=tmp, XDG_RUNTIME_DIR=tmp, PIPEWIRE_RUNTIME_DIR=tmp,
               PIPEWIRE_REMOTE='pipewire-0', PULSE_SERVER='unix:' + tmp + '/pulse/native',
               GDK_BACKEND='x11', LIBGL_ALWAYS_SOFTWARE='1', WEBKIT_DISABLE_DMABUF_RENDERER='1',
               NO_AT_BRIDGE='1', GSETTINGS_BACKEND='memory', ALSOFT_DRIVERS='null',
               GST_AUDIO_SINK='fakesink', GST_AUDIO_SRC='audiotestsrc', GST_VIDEO_SRC='videotestsrc')
    return env


def verify(result, archive):
    assert result['origin'] == 'tauri://localhost/studio/index.html', result
    assert result['ipc'] == 1280 * 720 * 4 and result['webgl2'] is True, result
    audio = result['audioWorklet']
    assert isinstance(audio, dict) and audio['rate'] == 48000 and 0.1 < audio['peak'] <= 1, result
    recording = result['recording']
    assert isinstance(recording, dict) and recording['bytes'] > 0 and recording['mime'].startswith('video/'), result
    boot = result['boot']
    assert isinstance(boot, dict) and boot['renderer'] == 'Aha · 3D', result
    assert boot['broadcast'] and boot['sync'] and 1000 < boot['ink'] < 1280 * 720, result
    model = result['model']
    if not archive:
        assert model is None, result
        return
    assert isinstance(model, dict) and model['bytes'] == archive.stat().st_size, result
    assert 1000 < model['ink'] < 1280 * 720 and model['from3D'] > 1000, result
    if archive.suffix == '.zip':
        left, right = model['left'], model['right']
        assert left['count'] > 5, result
        if archive.name == 'eye-ribbon.zip':
            assert right['count'] == 0, result  # single eye
        elif archive.name == 'aha-2d.zip':
            assert right['count'] > 5 and left['minX'] > right['maxX'], result
        else:
            assert right['count'] > 5, result
    else:
        assert model['turn']['count'] > 500, result
    assert model['restored'] == boot['renderer'] and model['fromModel'] > 1000, result
    assert abs(model['restoredInk'] - boot['ink']) < boot['ink'] * 0.1, result


def probe(env, archive=None):
    command = ['dbus-run-session', '--', 'target/debug/dabney-app', '--studio', '--probe']
    if archive:
        command.append('--manual-glb' if archive.suffix == '.glb' else f'--private-{archive.suffix[1:]}-stdin')
    with child(['Xvfb', '-displayfd', '1', '-nolisten', 'tcp', '-screen', '0', '1440x960x24'],
               env, stdout=sp.PIPE) as x:
        display = int(x.stdout.readline())
        with (archive.open('rb') if archive else contextlib.nullcontext(sp.DEVNULL)) as source, \
                child(command, {**env, 'DISPLAY': ':' + str(display)}, stdin=source,
                      stdout=sp.PIPE, stderr=sp.STDOUT) as app:
            log = b''
            with selectors.DefaultSelector() as selector:
                selector.register(app.stdout, selectors.EVENT_READ)
                deadline = time.monotonic() + 120
                while selector.select(max(0, deadline - time.monotonic())):
                    chunk = os.read(app.stdout.fileno(), 65536)
                    if not chunk:
                        break
                    print(chunk.decode(errors='replace'), end='', flush=True)
                    log += chunk
                    key = b'DABNEY_WEBVIEW_PROBE='
                    if key in log and b'\n' in log.split(key)[-1]:
                        result = json.loads(log.split(key)[-1].splitlines()[0])
                        verify(result, archive)
                        return result
            raise RuntimeError('Studio webview probe did not finish')


def pipewire(env, tmp):
    fixture = str(Path(tmp) / 'fixture')
    flags = sp.check_output(['pkg-config', '--cflags', '--libs', 'libpipewire-0.3'], text=True).split()
    sp.run(['cc', '-O2', '-Wall', '-Werror', 'src-tauri/tests/studio-output.c', *flags, '-lm', '-o', fixture], check=True)
    assert env['PIPEWIRE_RUNTIME_DIR'] == env['HOME'] == env['XDG_RUNTIME_DIR'] == tmp
    assert env['PIPEWIRE_REMOTE'] == 'pipewire-0'
    env = {**env, 'STUDIO_TEST_RUNTIME': tmp}
    def run(*args):
        return sp.check_output(args, env=env, text=True, timeout=3)
    def nodes():
        return {n['info']['props']['node.name']: n['info']['props'] for n in json.loads(run('pw-dump'))
                if n['type'] == 'PipeWire:Interface:Node'}
    def wait_for(predicate):
        for _ in range(100):
            if predicate():
                return
            time.sleep(0.02)
        raise TimeoutError('PipeWire graph was not ready')
    with child(['pipewire'], env):
        wait_for(lambda: (Path(tmp) / 'pipewire-0').is_socket())
        initial = nodes()
        assert all('Dummy' in name or 'Freewheel' in name for name in initial), initial.keys()
        with child([fixture], env, stdout=sp.PIPE, text=True) as process:
            assert process.stdout.readline().strip() == 'READY'
            wait_for(lambda: 'fixture.audio' in nodes() and 'fixture.video' in nodes())
            graph = nodes()
            print('Ports:', run('pw-link', '-o'), run('pw-link', '-i'), flush=True)
            for device, kind, label in [('mic', 'Audio', 'Mic'), ('camera', 'Video', 'Camera')]:
                props = graph['dabney.vtuber.' + device]
                assert props['media.class'] == kind + '/Source'
                assert props['node.description'] == 'Dabney VTuber ' + label
                run('pw-link', 'dabney.vtuber.' + device, 'fixture.' + kind.lower())
            log, _ = process.communicate(timeout=8)
            print(log, flush=True)
            assert process.returncode == 0, process.returncode
        wait_for(lambda: set(nodes()) == set(initial))
        print('Explicit stop released both virtual sources')
        with child([fixture], env, stdout=sp.PIPE, text=True) as process:
            assert process.stdout.readline().strip() == 'READY'
            assert 'dabney.vtuber.mic' in nodes() and 'dabney.vtuber.camera' in nodes()
            process.kill()
            process.wait(timeout=3)
        wait_for(lambda: set(nodes()) == set(initial))
        print('Forced exit released both virtual sources')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--webview', action='store_true')
    mode.add_argument('--pipewire', action='store_true')
    fixture = parser.add_mutually_exclusive_group()
    fixture.add_argument('--private-zip', type=Path, help='Authorized local Cubism ZIP')
    fixture.add_argument('--private-vrm', type=Path, help='Authorized local VRM 1.0 model')
    fixture.add_argument('--manual-glb', action='store_true', help='Map the bundled Aha GLB manually')
    args = parser.parse_args()
    archive = args.private_zip or args.private_vrm
    if archive and (not args.webview or not archive.is_absolute() or not archive.is_file()
                    or archive.is_symlink() or archive.resolve().is_relative_to(Path.cwd().resolve())
                    or archive.suffix != ('.zip' if args.private_zip else '.vrm')):
        parser.error('Use --webview and an absolute path to an authorized export outside the checkout')
    if args.manual_glb:
        if not args.webview:
            parser.error('Use --manual-glb with --webview')
        archive = Path('public/vtuber/studio/aha/aha.glb')
    with tempfile.TemporaryDirectory(prefix='studio-private-') as tmp:
        if not args.pipewire:
            probe(environment(tmp), archive)
        if not args.webview:
            pipewire(environment(tmp), tmp)
