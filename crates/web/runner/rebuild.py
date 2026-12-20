"""Rebuild from local Git objects, without previous build products, weights or recordings.

Run from the website root inside nix develop with Emscripten 6.0.9, CMake 4.5,
Ninja, and the VL3 Rust toolchain on PATH. Pass the VL3 checkout and an unused
build directory outside it. Use that directory as stage.py's lab argument.
"""
import os
from pathlib import Path
import subprocess
import sys

import stage


def clone(src, dst, revision):
    subprocess.run(['git', 'clone', '--shared', '--no-checkout', src, dst], check=True)
    subprocess.run(['git', '-C', dst, 'checkout', '--detach', revision], check=True)
    stage.checkout(dst, (revision,))


def rebuild(src, dst):
    stage.approved_lab(src)
    engine = src / 'private/audio.cpp'
    stage.checkout(engine, (stage.ENGINE,))
    archive = 'private/ports/emdawnwebgpu.175430.zip'
    port = stage.local(src, archive, stage.PORT)
    dst.mkdir(parents=True, mode=0o700, exist_ok=False)
    clone(src, dst, stage.git(src, 'rev-parse', 'HEAD').strip())
    clone(engine, dst / 'private/audio.cpp', stage.ENGINE)
    (dst / archive).parent.mkdir()
    (dst / archive).write_bytes(port)
    # ggml embeds __FILE__ in assertion diagnostics, even in release builds.
    # Reject any unremapped output instead of distributing workstation paths.
    env = {**os.environ, 'JOBS': '4', 'EMCC_CORES': '4', 'CCACHE_DISABLE': '1',
           'EMCC_CFLAGS': f'-ffile-prefix-map={dst}=/vl3'}
    subprocess.run(['bash', 'browser/build'], cwd=dst, check=True, env=env)
    # CMake compiler detection can leave these probes at the source root.
    for name in ('a.out.js', 'a.out.wasm'):
        probe = dst / name
        if probe.is_file() and not probe.is_symlink():
            probe.rename(dst / 'private' / name)
    stage.approved_lab(dst)
    for name, pin in stage.BINARIES.items():
        stage.local(dst, 'private/wasm32/bin/' + name, pin)
        print(name, pin)


if __name__ == '__main__':
    source, output = sys.argv[1:]
    rebuild(Path(source).resolve(strict=True), Path(output).absolute())
