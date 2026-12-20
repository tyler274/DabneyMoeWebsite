import unittest
from unittest.mock import patch

import ci_scope


class ScopeTests(unittest.TestCase):
    def test_release_inputs_are_not_docs(self):
        for path in ('crates/vtuber-studio/Cargo.toml', 'crates/vtuber-studio/Cargo.lock',
                     'public/vtuber/studio/aha/rig.json', 'public/vtuber/studio/renderer_bg.wasm',
                     'public/vtuber/studio/NOTICE.md', 'scripts/vtuber/package-lock.json',
                     'scripts/run-verus.sh', 'scripts/verify-vtuber.py', 'scripts/verify-renderer.sh',
                     '.github/workflows/vtuber.yml'):
            with self.subTest(path=path), patch('ci_scope.changed_paths', return_value=([path], None)):
                self.assertEqual(ci_scope.select('push', {})[:3], (True, False, False))

    def test_full_build_and_skip(self):
        self.assertEqual(ci_scope.select('workflow_dispatch', {})[:3], (True, True, True))
        for path, expected in [('crates/ui/src/vtuber.rs', True), ('docs/vtuber-hair.md', False)]:
            with patch('ci_scope.changed_paths', return_value=([path], None)):
                self.assertEqual(ci_scope.select('push', {})[:3], (expected,) * 3)

    def test_deploy_requires_gate(self):
        from pathlib import Path
        workflow = Path('.github/workflows/ci.yml').read_text()
        deploy = workflow.split('\n  deploy:\n')[1]
        self.assertIn('needs.vtuber.result == \'success\'', deploy)
        self.assertRegex(deploy, r'needs: \[[^\]]*\bvtuber\b')
        self.assertIn('uses: ./.github/workflows/vtuber.yml', workflow)


if __name__ == '__main__':
    unittest.main()
