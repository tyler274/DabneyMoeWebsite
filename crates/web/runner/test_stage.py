"""nix develop --command python -B crates/web/runner/test_stage.py [VL3 VL1 ROOT]

Optional arguments run the full local build in a disposable directory, using
stage.py's inputs. No network or external fixtures needed for negative tests.
"""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import stage


class Staging(unittest.TestCase):
    inputs = None

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / 'runtime'

    def test_bad_digest_missing_file_and_symlink(self):
        path = self.root / 'LICENSE'
        with self.assertRaises(FileNotFoundError):
            stage.local(self.root, 'LICENSE', stage.PORT)
        path.write_bytes(b'substituted')
        with self.assertRaisesRegex(ValueError, 'Unrecognized'):
            stage.local(self.root, 'LICENSE', stage.PORT)
        (self.root / 'alias').symlink_to(path)
        with self.assertRaisesRegex(ValueError, 'Unsafe'):
            stage.local(self.root, 'alias', hashlib.sha256(path.read_bytes()).hexdigest())

    def test_refuse_dirty_or_wrong_revision(self):
        def git(*args):
            subprocess.run(['git', '-C', self.root, *args], check=True)
        git('init', '-q')
        git('-c', 'user.name=test', '-c', 'user.email=test@example.org',
            '-c', 'commit.gpgsign=false', 'commit', '-qm', 'fixture', '--allow-empty')
        with self.assertRaises(ValueError):
            stage.checkout(self.root, stage.LAB_REVISIONS)
        revision = stage.git(self.root, 'rev-parse', 'HEAD').strip()
        stage.checkout(self.root, (revision,))
        (self.root / 'dirty').touch()
        with self.assertRaises(ValueError):
            stage.checkout(self.root, (revision,))

    def test_reject_unverified_reference_without_extracting(self):
        archive = self.root / 'release.zip'
        with zipfile.ZipFile(archive, 'w') as package:
            package.writestr('../escape', b'not a target')
            package.writestr('v1/sources/target.wav', bytes(383564))
        with self.assertRaisesRegex(ValueError, 'Unrecognized target.wav'):
            stage.reference(archive)
        self.assertEqual(list(self.root.iterdir()), [archive])

    def test_never_replace_output(self):
        self.output.mkdir()
        with self.assertRaises(FileExistsError):
            stage.stage(self.root, self.root, self.root, self.output)

    def test_build_failure_is_atomic(self):
        with (patch.object(stage, 'notices', return_value=b'fixture'),
              patch.object(stage, 'reference', return_value=b'fixture'),
              patch.object(stage, 'local', return_value=b'fixture'),
              patch.object(subprocess, 'run', side_effect=OSError('compiler unavailable'))):
            with self.assertRaisesRegex(OSError, 'compiler unavailable'):
                stage.stage(self.root, self.root, self.root, self.output)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_embedded_workstation_path_rejected_before_install(self):
        with (patch.object(stage, 'notices', return_value=b'fixture'),
              patch.object(stage, 'reference', return_value=b'fixture'),
              patch.object(stage, 'local', return_value=b'/home/builder/source'),
              patch.object(subprocess, 'check_output', return_value='/sysroot'),
              patch.object(subprocess, 'run')):
            with self.assertRaisesRegex(ValueError, 'Unexpected build path'):
                stage.stage(self.root, self.root, self.root, self.output)
        self.assertEqual(list(self.root.iterdir()), [])

    def test_approved_inputs(self):
        if not self.inputs:
            self.skipTest('supply VL3 VL1 ROOT for local proof')
        lab, release, emscripten = self.inputs
        stage.stage(lab, release, emscripten, self.output)
        self.assertEqual({p.name for p in self.output.iterdir()},
                         {*stage.BINARIES, 'controller.wasm', 'notices.txt', 'target.wav'})
        text = (self.output / 'notices.txt').read_bytes()
        self.assertEqual(text, stage.notices(lab, emscripten))
        for token in ['external/libyaml/License', 'Kirill Simonov', 'WaniKani',
                      'Yanyi Wu', 'Max-Planck-Society', 'CLDR 48', 'UNICODE LICENSE V3',
                      'The transcribe.cpp authors', 'Jeffrey Quesnelle', 'NVIDIA CORPORATION',
                      'Rich Felker', 'Joyent', 'The Dawn & Tint Authors', '"WebGPU native"',
                      'Copyright 2019 The Emscripten Authors', 'Copyright 2024 The Emscripten Authors']:
            self.assertIn(token.encode(), text, token)
        for token in ['2005-2011 David Schultz', 'Developed at SunPro', 'Developed at SunSoft',
                      '2008 Steven G. Kargl, David Schultz, Bruce D. Evans', '2011 by Lynn Ochs',
                      '2018, Arm Limited', '2017-2018, Arm Limited', '-ffile-prefix-map', 'Copyright (c) 2026 Tyler Port',
                      'The Rust Project Developers', 'The Rust Standard Library',
                      'exact original import revision is not established']:
            self.assertIn(token.encode(), text, token)
        fmaf = text.split(b'/src/math/fmaf.c\n\n', 1)[1].split(b'\n\n', 1)[0]
        self.assertIn(b'2. Redistributions in binary form must reproduce', fmaf)
        self.assertTrue(fmaf.endswith(b'SUCH DAMAGE.\n */'))
        for token in [b'\r', b'/home/', b'/nix/store/', b'/tmp/', b'review pending']:
            self.assertNotIn(token, text)
        print('notices.txt:', len(text), hashlib.sha256(text).hexdigest())
        with patch.dict(stage.CREDITS, {}, clear=True):
            with self.assertRaisesRegex(ValueError, 'notice inventory'):
                stage.notices(lab, emscripten)
        last, pin = stage.MUSL_HEADERS['math/fmaf.c']
        with patch.dict(stage.MUSL_HEADERS, {'math/fmaf.c': (last, '0' * 64)}):
            with self.assertRaisesRegex(ValueError, 'math/fmaf.c'):
                stage.notices(lab, emscripten)
        with patch.dict(stage.MUSL_HEADERS, {'math/fmaf.c': (last - 2, pin)}):
            with self.assertRaisesRegex(ValueError, 'notice inventory'):
                stage.notices(lab, emscripten)
        with patch.object(stage, 'PORT', '0' * 64):
            with self.assertRaisesRegex(ValueError, 'emdawnwebgpu'):
                stage.notices(lab, emscripten)


if __name__ == '__main__':
    if len(sys.argv) == 4:
        Staging.inputs = tuple(map(Path, sys.argv[1:]))
        del sys.argv[1:]
    unittest.main(verbosity=2)
