"""Run in nix develop. Private PipeWire instance, no session manager or hardware."""
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import sys
import tempfile
import time


helper = runpy.run_path(str(Path(__file__).with_name('test-vtuber-desktop.py')))
child = helper['child']


def wait_for(test, timeout=3):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = test()
        if result:
            return result
        time.sleep(0.05)
    raise TimeoutError(test)


def test(tmp):
    exe = tmp + '/fixture'
    flags = sp.check_output(['pkg-config', '--cflags', '--libs', 'libpipewire-0.3'], text=True).split()
    sp.run(['cc', '-Wall', '-Wextra', '-Werror', '-O2', 'src-tauri/tests/studio-streams.c',
            '-o', exe, *flags, '-lm'], check=True)
    env = {k: os.environ[k] for k in ('PATH', 'LD_LIBRARY_PATH') if k in os.environ}
    env.update(HOME=tmp, XDG_RUNTIME_DIR=tmp, PIPEWIRE_RUNTIME_DIR=tmp, PIPEWIRE_REMOTE='pipewire-0')

    def graph():
        data = json.loads(sp.check_output(['pw-dump'], env=env, timeout=2))
        return {d['info']['props']['node.name']: d['info']['props'] for d in data
                if d['type'].endswith(':Node') and 'node.name' in d['info']['props']}

    def ports(flag):
        raw = sp.check_output(['pw-link', flag], text=True, env=env, timeout=2)
        return {p.partition(':')[0]: p for p in raw.splitlines()}

    def verify(receive_only=False):
        with child([exe] + (['--receive'] if receive_only else []), env) as fixture:
            wait_for(lambda: 'fixture.video' in graph())
            sources, sinks, names = ports('-o'), ports('-i'), graph()
            print('private graph', sources, sinks, flush=True)
            for kind, name, label in [('Video', 'camera', 'Camera'), ('Audio', 'mic', 'Mic')]:
                key = 'dabney.vtuber.' + name
                assert names[key]['node.description'] == 'Dabney VTuber ' + label
                assert names[key]['media.class'] == kind + '/Source'
                sp.run(['pw-link', sources[key], sinks['fixture.' + kind.lower()]], env=env, check=True)
            assert fixture.wait(timeout=12) == 0

    with child(['pipewire'], env):
        wait_for(lambda: (Path(tmp) / 'pipewire-0').is_socket())
        initial = graph()
        assert not [k for k in initial if k.startswith('dabney.')]
        verify()
        wait_for(lambda: graph().keys() == initial.keys())
        with child([exe], env) as crash:
            wait_for(lambda: 'fixture.video' in graph())
            crash.kill()
            crash.wait(timeout=5)
        wait_for(lambda: graph().keys() == initial.keys())
        print('Passive startup, 120 ms cap, normal close and forced process teardown passed')
        if '--webview' not in sys.argv:
            return
        ui = helper['environment'](tmp)
        # No session manager: autoaudiosink must not wait for an unlinked
        # playback stream. Only the native publisher needs PipeWire access.
        ui['GST_PLUGIN_FEATURE_RANK'] = 'pipewiresink:NONE,pulsesink:NONE,alsasink:NONE,openalsink:NONE'
        with child(['Xvfb', '-displayfd', '1', '-nolisten', 'tcp', '-screen', '0', '1440x960x24'],
                   ui, stdout=sp.PIPE) as x:
            ui['DISPLAY'] = ':' + str(int(x.stdout.readline()))
            with child(['dbus-run-session', '--', 'target/debug/dabney-app', '--studio', '--probe', '--output-fixture'],
                       ui, stdout=sp.PIPE, stderr=sp.STDOUT) as app:
                import threading
                messages = []

                def read_result():
                    for line in app.stdout:
                        if not line.startswith((b'dbus-daemon', b'(/nix/store', b'\n')):
                            print(line.decode(errors='replace'), flush=True)
                        if b'DABNEY_WEBVIEW_PROBE=' in line:
                            messages.append(json.loads(line.split(b'DABNEY_WEBVIEW_PROBE=')[1]))

                threading.Thread(target=read_result, daemon=True).start()
                wait_for(lambda: 'dabney.vtuber.mic' in graph() or messages, 30)
                assert not messages, messages
                verify(receive_only=True)
                wait_for(lambda: messages, 8)
                assert messages[0]['sourceRetained'], messages
                assert messages[0]['messages'][-1] == 'Audio route changed. Start output again.', messages
                wait_for(lambda: not [k for k in graph() if k.startswith('dabney.')])
                print('WebKit selected stream, program canvas, route change and teardown passed')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='studio-private-') as temp:
        test(temp)
