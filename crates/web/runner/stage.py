"""Offline provisioning for dabney.moe. From the website root:

nix develop --command python crates/web/runner/stage.py VL3 VL1 --emscripten ROOT

VL3: output of rebuild.py with the path-remapped OmniVoice build.
VL1: extracted v1 release root or the original voice-lab-v1.zip.
ROOT: Emscripten 6.0.9 share/emscripten directory used for the build.
Use --output crates/web/runner/runtime for an initial package. For verification,
rebuild into a new directory and compare with the embedded release via test_stage.py.
Staging does not download weights, rebuild the engine or grant reuse rights.
"""
import argparse
import hashlib
import io
from html.parser import HTMLParser
from pathlib import Path
import subprocess
import tempfile
import zipfile

RUNNER = Path(__file__).resolve().parent
LAB_REVISIONS = (
    'f3ec2e74aafa2c7684515da754253c3fdb91c2fd',
    '7b9f7dc1e4dc4f77ee39180a0fdedd511ca84c65',
)
BROWSER = 'b9c3c9cbf8ff7103d98ad5971b40d3f6135fe1f9'
ENGINE = 'd6a633d1fdc0c5f88f9df385750b305dadf95528'
DAWN = 'v20260423.175430'
PORT = '3ad7ebe95a4a20764df46c5a63b0ad489782aee26804fff8511d9797c10e732f'
WAV = '13d4c957156acd5f87457bc20c28edb4681cbf63c21f6fbce1c0855bd97ca01a'
BINARIES = {
    'audiocpp_cli.js': 'f722c8feffc00553a6f5bdfbdbc0b56470ae2688d86ffc165387574e4cbf3047',
    'audiocpp_cli.wasm': '33053b77a2ddb4d7173792e66caa4e2892d4a71b79923b9adb88abe06c6d5ad0',
}
TOOLCHAIN = {
    'LICENSE': '620a78084fc7ca97c0b5dea9abf891f3ffcadfdbf305276f099c9c4e12fc1d86',
    'AUTHORS': '018d4191aa649d5c82ba1b2f9117b9902648792c89d5f0d5564a689dc4198aaa',
    'system/lib/libc/musl/COPYRIGHT': 'b870108ec5e7790e9f9919064f1b9421d62d5f9b0e6c230c6adf7ea2da62e97b',
    'system/lib/libcxx/LICENSE.TXT': '539dd7aed86e8a4f12cbdd0e6c50c189c7d74847e4fecc64ce2c6ee3a01da38b',
    'system/lib/libcxxabi/LICENSE.TXT': 'e2b35be49f7284a45b7baca8fc7b3ab7440e7902392b2528a457816b5bb2a15c',
    'system/lib/compiler-rt/LICENSE.TXT': '1a8f1058753f1ba890de984e48f0242a3a5c29a6a8f2ed9fd813f36985387e8d',
    'system/lib/libunwind/LICENSE.TXT': 'b5efebcaca80879234098e52d1725e6d9eb8fb96a19fce625d39184b705f7b6d',
}
# Last inclusive header line and whole-source hash. Keep one instance of each
# distinct notice from the mapped math routines, including both SunSoft forms.
MUSL_HEADERS = {
    'math/fmaf.c': (26, '8cef4678e7e82d5be0775e51ac11bbcb680f39005482470f5cfb3ed201cd3620'),
    'math/cos.c': (11, '3a74e054057d636fa494bdd76a53a40db5cee618264f6ab31cb0538ba63c6bda'),
    'math/acos.c': (11, 'cc6f9017e7e2e0ef01516fa12c68aa63865e6415c90dc039dfce9abffae09a4c'),
    'math/__cosl.c': (13, 'fd644ce4ab8797b1220e2197b284212094a3b299bdf2c4faf66ead81b0fc620d'),
    'stdlib/qsort.c': (20, 'abed1def27c0e44baa761e715ad0ad3e7b6802e739d7049f6048b7732a92741e'),
    'math/exp.c': (6, '7db56f21ca9b8915d36dd5099b707aafeb6a736eae798e19b76b074764e75f34'),
    'math/expf.c': (6, '225123b9b3a47a083c06f2580c6b73d5cadae5cec545f9e928f7041ff837b4b4'),
}
# Inclusive lines in the pinned Git tree, not the worktree. Include compiled
# components conservatively even when the final linker may discard them.
CREDITS = {
    'src/framework/audio/detail/speech_fft_internal.h': (1, 43),
    'src/framework/text/pronunciation/jieba_segmenter.cpp': (1, 25),
    'src/framework/text/transliteration/japanese_kana.cpp': (1, 23),
    'src/framework/text/TN/hindi.cpp': (31, 32),
    'src/framework/decoders/ctc_host_decoder.cpp': (1, 2),
    'src/framework/audio/kaldi_fbank.cpp': (19, 21),
    'external/ggml/src/ggml-cpu/ops.cpp': (5813, 5814),
}


def checked(data, pin, label):
    actual = hashlib.sha256(data).hexdigest()
    if actual != pin:
        raise ValueError(f'Unrecognized {label} ({actual}). Review provenance before updating pins.')
    return data


def local(root, name, pin, limit=8_000_000):
    path = root.resolve(strict=True) / name
    if path.resolve(strict=True) != path or not path.is_file() or path.stat().st_size > limit:
        raise ValueError(f'Unsafe input: {name}')
    return checked(path.read_bytes(), pin, name)


def git(root, *args):
    return subprocess.check_output([
        'git', '--no-replace-objects', '--no-lazy-fetch', '--no-optional-locks',
        '-C', root, '-c', 'core.fsmonitor=false', *args,
    ]).decode('utf-8')


def checkout(root, revisions):
    if (git(root, 'rev-parse', 'HEAD').strip() not in revisions
            or git(root, 'rev-parse', '--show-prefix').strip()
            or git(root, 'status', '--porcelain', '--untracked-files=normal')):
        raise ValueError(f'Expected clean approved checkout: {root.name}')


def approved_lab(lab):
    checkout(lab, LAB_REVISIONS)
    if git(lab, 'rev-parse', 'HEAD:browser').strip() != BROWSER:
        raise ValueError('Wrong browser source tree')


def controller_notices():
    root = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
    def rust_input(name, pin):
        path = (root / name).resolve(strict=True)
        return local(path.parent, path.name, pin)

    source = rust_input('share/doc/rust/COPYRIGHT-library.html',
                        '78c163fcec50e64bfd85fedb850c273595602fafa2b41f30f75d4e410b80ee83')
    # The Nix sysroot links to immutable inputs. Pin their resolved contents and
    # emit only text, preserving paragraphs inside the actual license blocks.
    parser = HTMLParser()
    chunks = []
    parser.handle_data = chunks.append
    parser.feed(source.decode())
    parser.close()
    return [
        'Website controller and runner',
        local(RUNNER.parents[2], 'LICENSE', '0585bda88c1427706eee645252d6a0de0a329bcbb35e736a9139a1682afbb333').decode(),
        'Rust 1.96.0: https://github.com/rust-lang/rust/tree/ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96',
        '\n'.join(line.rstrip() for line in ''.join(chunks).splitlines() if line.strip()),
        rust_input('lib/rustlib/src/rust/library/compiler-builtins/LICENSE.txt',
                   'ab6eec6caf0fa5775e411c7a8bc6a45c4ef2956b0980b157ab74fc5cd62a928b').decode(),
    ]


def notices(lab, emscripten):
    approved_lab(lab)
    engine = lab.resolve() / 'private/audio.cpp'
    if engine.resolve(strict=True) != engine:
        raise ValueError('Unexpected engine symlink')
    checkout(engine, (ENGINE,))
    sections = [
        'Runtime notices for the pinned audio.cpp JS and WASM below.\n'
        'The VL3 build uses -ffile-prefix-map to remove local checkout paths. The original\n'
        'link map identified 466 distinct archive-member and CLI object labels before Binaryen\n'
        'optimization. Notices also cover compiled components not retained by the linker.',
        f'https://github.com/tyler274/voice-lab/tree/{LAB_REVISIONS[0]}/browser (tree {BROWSER})',
        f'Reference: https://github.com/tyler274/voice-lab/releases/tag/v1 sources/target.wav SHA-256 {WAV}',
        'v1/NOTICE.txt: Aha / Nihilux recordings, excerpts, transcripts and generated examples are\n'
        'included with permission for this comparison. No general license to reuse\n'
        'the voice or recordings is granted. No model weights are included.',
        'Separate permission for dabney.moe: visitors may generate their own text in Aha’s voice\n'
        'using this website. This does not grant general reuse rights or change the v1 terms.',
        'No model weights included. OmniVoice weights: CC BY-NC, noncommercial only.\n'
        'https://huggingface.co/k2-fsa/OmniVoice/blob/3fc979d1cd72492cd679c5ac2611e0d7ac047ba1/README.md',
        f'audio.cpp https://github.com/0xShug0/audio.cpp/tree/{ENGINE}',
        *(f'{name} SHA-256 {pin}' for name, pin in BINARIES.items()),
        'MIT terms in external/ggml/LICENSE also apply to the following MIT credits:\n'
        'llama.cpp tokenizer (ggml authors), YaRN and transcribe.cpp. The four tokenizer Unicode\n'
        'files match the following llama.cpp source after newline normalization. The BPE code\n'
        'is adapted; the exact original import revision is not established.\n'
        'https://github.com/ggml-org/llama.cpp/tree/0d049d6a9245ccffc6073743ff8b6bb24ac6a47b/src\n'
        'https://github.com/handy-computer/transcribe.cpp/blob/c87109304c42707867f926fb7b9c378d9f46df8a/LICENSE',
    ]
    paths = git(engine, 'ls-tree', '-r', '--name-only', ENGINE, 'LICENSE', 'external').splitlines()
    for name in paths:
        if Path(name).name.upper().startswith(('LICENSE', 'NOTICE', 'COPYING')):
            sections.extend([name, git(engine, 'cat-file', 'blob', f'{ENGINE}:{name}')])
    for name, (first, last) in CREDITS.items():
        lines = git(engine, 'cat-file', 'blob', f'{ENGINE}:{name}').splitlines()
        sections.extend([name, '\n'.join(lines[first - 1:last])])
    sections.extend([
        'CLDR 48: https://github.com/unicode-org/cldr/blob/release-48/LICENSE',
        local(RUNNER, 'cldr48-LICENSE.txt', 'b4c0ae8ef04f7059f96ce5bbe0467f9fe6f6d81bbe13517701dfeb961fb4d0b6').decode(),
        'Emscripten 6.0.9-git, clang 22.1.8 https://github.com/emscripten-core/emscripten/tree/6.0.9',
    ])
    for name, pin in TOOLCHAIN.items():
        sections.extend([name, local(emscripten, name, pin).decode()])
    sections.append('Additional musl notices. Arm MIT terms: see system/lib/libc/musl/COPYRIGHT above.')
    for source, (last, pin) in MUSL_HEADERS.items():
        name = 'system/lib/libc/musl/src/' + source
        lines = local(emscripten, name, pin).decode().splitlines()
        sections.extend([name, '\n'.join(lines[:last])])
    local(emscripten, 'tools/ports/emdawnwebgpu.py', '2b7d064ed0952771eaecac3b67c703f8da5d9a49f1af9d4c0fe6d6af1e221e0d')
    archive = local(lab, 'private/ports/emdawnwebgpu.175430.zip', PORT)
    sections.append(f'https://github.com/google/dawn/releases/download/{DAWN}/emdawnwebgpu_pkg-{DAWN}.zip SHA-256 {PORT}')
    with zipfile.ZipFile(io.BytesIO(archive)) as package:
        for name, count in [('VERSION.txt', None), ('webgpu/src/LICENSE', None),
                            ('webgpu/src/library_webgpu.js', 5), ('webgpu/src/webgpu.cpp', 4),
                            ('webgpu_cpp/LICENSE', None), ('webgpu/include/webgpu/webgpu.h', 29)]:
            body = package.read('emdawnwebgpu_pkg/' + name).decode()
            sections.extend([name, '\n'.join(body.splitlines()[:count])])
    sections.extend(controller_notices())
    text = '\n\n'.join(section.replace('\r\n', '\n').strip() for section in sections)
    text = '\n'.join(line.rstrip() for line in text.split('\n')) + '\n'
    # Pin the assembled result too: omissions, moved excerpts or changed license
    # discovery must trigger review even if each remaining input is authentic.
    return checked(text.encode('utf-8'),
                   '135964b3c26b2f7568a437cec19d8f178b4e70e006a225d6c4eaffe68f8fe7c9',
                   'runtime notice inventory')


def reference(release):
    notice = 'ff654becefea020b000a3d06d6ffe383e85254b7b1f7083c14e314bf99c03c30'
    if release.is_dir():
        local(release, 'NOTICE.txt', notice, limit=2000)
        return local(release, 'sources/target.wav', WAV)
    if release.is_symlink() or not release.is_file():
        raise ValueError('Expected release directory or regular ZIP file')
    with zipfile.ZipFile(release) as archive:
        info = archive.getinfo('v1/sources/target.wav')
        if info.file_size != 383564 or info.compress_size > 1_000_000:
            raise ValueError('Unexpected reference size')
        audio = checked(archive.read(info), WAV, 'target.wav')
        terms = archive.getinfo('v1/NOTICE.txt')
        if terms.file_size != 1758 or terms.compress_size > 2000:
            raise ValueError('Unexpected release notice size')
        checked(archive.read(terms), notice, 'NOTICE.txt')
        return audio


def stage(lab, release, emscripten, output):
    if output.exists() or output.is_symlink():
        raise FileExistsError('Refusing to replace an existing output')
    files = {'notices.txt': notices(lab, emscripten), 'target.wav': reference(release)}
    for name, pin in BINARIES.items():
        files[name] = local(lab, 'private/wasm32/bin/' + name, pin)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        work = Path(temp)
        out = work / 'runtime'
        out.mkdir(mode=0o700)
        # Keep rustc's source path independent of the checkout location.
        src = Path('crates/web/runner/controller.rs')
        if src.resolve(strict=True) != RUNNER / 'controller.rs':
            raise ValueError('Run from the website root')
        subprocess.run(['rustfmt', '--check', src], check=True)
        subprocess.run(['rustc', '--test', src, '-o', work / 'voice-test'], check=True)
        subprocess.run([work / 'voice-test'], check=True)
        sysroot = subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip()
        subprocess.run(['rustc', '--crate-type', 'cdylib', '--target', 'wasm32-unknown-unknown',
                        f'--remap-path-prefix={sysroot}=/rust', '-O', src, '-o', out / 'controller.wasm'], check=True)
        files['controller.wasm'] = local(out, 'controller.wasm',
                                         '9587510d1610f6eb0631bd164d089b3ecd84fbd9d8f5a7abdb0cfe778696cdc5')
        for name, data in files.items():
            # Emscripten creates this virtual directory in its in-memory FS.
            scan = data.replace(b'"/home/web_user"', b'') if name == 'audiocpp_cli.js' else data
            if any(path in scan for path in (b'/home/', b'/tmp/', b'/nix/store/', b'/Users/')):
                raise ValueError(f'Unexpected build path in {name}')
            (out / name).write_bytes(data)
        out.rename(output)
    print('Verified five-file Voice Lab bundle for dabney.moe. No weights included.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('lab', type=Path)
    parser.add_argument('release', type=Path)
    parser.add_argument('--emscripten', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=Path('target/voice-runtime'))
    args = parser.parse_args()
    stage(args.lab, args.release, args.emscripten, args.output)
