import unittest
from unittest.mock import patch

import ci_scope


class ScopeTests(unittest.TestCase):
    def test_release_inputs_are_not_docs(self):
        for path in ('applets/vtuber/Cargo.toml',
                     'applets/vtuber/crates/vtuber-cli/src/main.rs',
                     'applets/vtuber/crates/vtuber-studio/Cargo.toml',
                     'applets/vtuber/crates/vtuber-studio/Cargo.lock',
                     'public/vtuber/studio/aha/rig.json', 'public/vtuber/studio/renderer_bg.wasm',
                     'public/vtuber/studio/NOTICE.md', 'public/vtuber/studio/desktop.js'):
            with self.subTest(path=path), patch('ci_scope.changed_paths', return_value=([path], None)):
                self.assertEqual(ci_scope.select('push', {})[:3], (True, True, False))
        for path in ('scripts/vtuber/package-lock.json',
                     'scripts/run-verus.sh', 'scripts/verify-vtuber.py', 'scripts/verify-renderer.sh',
                     '.github/workflows/vtuber.yml'):
            with self.subTest(path=path), patch('ci_scope.changed_paths', return_value=([path], None)):
                self.assertEqual(ci_scope.select('push', {})[:3], (True, False, False))

    def test_full_build_and_skip(self):
        self.assertEqual(ci_scope.select('workflow_dispatch', {})[:3], (True, True, True))
        for path, expected in [
            ('crates/ui/src/vtuber.rs', True),
            ('applets/portfolio/crates/portfolio-core/src/lib.rs', True),
            ('applets/recovery/crates/recovery-index/src/lib.rs', True),
            ('applets/recovery/crates/recovery-ui/src/lib.rs', True),
            ('applets/curie/crates/clinical-workspace/src/lib.rs', True),
            ('applets/curie/crates/ui-cgm/src/lib.rs', True),
            ('applets/curie/crates/ui-byok-llm/src/lib.rs', True),
            ('applets/voice-lab/crates/voice-lab-core/src/lib.rs', True),
            ('applets/voice-lab/crates/voice-lab-ui/src/lib.rs', True),
            ('applets/voice-lab/crates/voice-lab-cli/src/main.rs', True),
            ('applets/forge/crates/forge/src/lib.rs', True),
            ('applets/forge/crates/forge-linear-sync/src/lib.rs', True),
            ('applets/forge/crates/forge-cli/src/main.rs', True),
            ('docs/vtuber-hair.md', False),
        ]:
            with patch('ci_scope.changed_paths', return_value=([path], None)):
                self.assertEqual(ci_scope.select('push', {})[:3], (expected,) * 3)

    def test_required_status_fails_closed(self):
        from pathlib import Path
        workflow = Path('.github/workflows/ci.yml').read_text()
        status = workflow.split('\n  test:\n')[1].split('\n  workspace-tests:\n')[0]
        self.assertIn('name: Test suite\n', status)
        self.assertIn("if: always() && needs.scope.outputs.build != 'false'", status)
        self.assertIn('needs: [scope, workspace-tests, vtuber]', status)
        for job in ('scope', 'workspace-tests', 'vtuber'):
            self.assertIn("test '${{ needs." + job + ".result }}' = success", status)

    def test_deploy_requires_gate(self):
        from pathlib import Path
        workflow = Path('.github/workflows/ci.yml').read_text()
        deploy = workflow.split('\n  deploy:\n')[1]
        self.assertIn('needs.vtuber.result == \'success\'', deploy)
        self.assertRegex(deploy, r'needs: \[[^\]]*\bvtuber\b')
        self.assertIn('uses: ./.github/workflows/vtuber.yml', workflow)


if __name__ == '__main__':
    unittest.main()
