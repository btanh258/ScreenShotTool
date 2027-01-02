"""Exercise the main and tag paths in throwaway Git repositories, never GitHub."""
from contextlib import chdir
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from scripts import plan_release as plan


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(chdir(root))
        plan.git('init', '--quiet', '-b', 'main')
        plan.git('config', 'user.name', 'Fixture')
        plan.git('config', 'user.email', 'test@example.invalid')
        plan.git('config', 'commit.gpgsign', 'false')
        plan.git('config', 'tag.gpgsign', 'false')
        Path('rust').mkdir()
        self.set_version('1.8.0')
        self.commit('Initial')
        plan.git('tag', 'v1.8.0')
        plan.git('tag', 'latest')
        self.published = ['v1.8.0', 'v1.7.9', 'latest', 'v2.0.0-rc1']
        self.enterContext(patch.object(plan, 'public_tags', return_value=self.published))

    def set_version(self, version):
        package = f'name = "screenshottool"\nversion = "{version}"\n'
        plan.MANIFEST.write_text('[package]\n' + package, encoding='utf-8')
        plan.LOCK.write_text('[[package]]\n' + package +
                             '\n[[package]]\nname = "other"\nversion = "1.8.0"\n', encoding='utf-8')

    def commit(self, subject):
        plan.git('add', '.')
        plan.git('commit', '-qm', subject)
        return plan.git('rev-parse', 'HEAD')

    def test_explicit_version_and_authored_notes_win(self):
        self.set_version('1.9.0')
        path = plan.notes_for('v1.9.0')
        path.parent.mkdir(parents=True)
        path.write_text('Ghi chú', encoding='utf-8')
        head = self.commit('New minor')
        self.assertEqual(plan.prepare(plan.MAIN, self.published), 'v1.9.0')
        self.assertEqual(plan.git('rev-parse', 'HEAD'), head)
        self.assertEqual(path.read_text(encoding='utf-8'), 'Ghi chú')

    def test_tag_only_patch_and_retries(self):
        Path('rust/example.rs').write_text('new')
        sha = self.commit('Sửa lỗi `ví dụ`')
        plan.git('init', '--bare', '--quiet', 'server.git')
        plan.git('remote', 'add', 'origin', str(Path('server.git').resolve()))
        plan.git('push', '-q', 'origin', 'main')
        plan.git('checkout', '--detach', '-q', sha)
        tag = plan.prepare(plan.MAIN, self.published)
        self.assertEqual(tag, 'v1.8.1')
        self.assertEqual(plan.crate(), tag)
        self.assertIn('version = "1.8.0"', plan.LOCK.read_text())
        self.assertIn('Sửa lỗi', plan.notes_for(tag).read_text(encoding='utf-8'))
        self.assertEqual(plan.git('rev-parse', 'main'), sha)
        self.assertFalse(plan.publish_tag(plan.MAIN, '0' * 40, tag))
        self.assertFalse(plan.git('ls-remote', '--tags', 'origin'))
        self.assertTrue(plan.publish_tag(plan.MAIN, sha, tag))
        plan.git('fetch', '-q', 'origin', '--tags')
        patched = plan.git('rev-parse', 'HEAD')
        plan.git('checkout', '-q', '--detach', sha)
        self.assertEqual(plan.prepare(plan.MAIN, self.published), tag)
        self.assertEqual(plan.git('rev-parse', 'HEAD'), patched)
        self.published.append(tag)
        self.assertFalse(plan.publish_tag(plan.MAIN, sha, tag))
        plan.git('checkout', '-q', 'main')
        self.assertIsNone(plan.prepare(plan.MAIN, self.published))
        Path('rust/example.rs').write_text('next')
        plan.git('add', 'rust')
        plan.git('commit', '-qm', 'Next')
        plan.git('checkout', '--detach', '-q')
        self.assertEqual(plan.prepare(plan.MAIN, self.published), 'v1.8.2')

    def test_docs_only_and_manual_rerun(self):
        Path('README.md').write_text('docs')
        self.commit('Only docs')
        self.assertIsNone(plan.prepare(plan.MAIN, self.published))
        plan.git('checkout', '--detach', '-q', 'v1.8.0')
        ref = 'refs/tags/v1.8.0'
        self.assertIsNone(plan.prepare(ref, self.published))
        self.assertEqual(plan.prepare(ref, self.published, validate=True), 'v1.8.0')

    def test_recovery_rejects_tag_with_different_application_source(self):
        Path('rust/main.rs').write_text('requested change')
        sha = self.commit('Main change')
        self.set_version('1.8.1')
        Path('rust/main.rs').write_text('unrelated change')
        self.commit('Package v1.8.1 from main')
        plan.git('tag', 'v1.8.1')
        plan.git('checkout', '-q', '--detach', sha)
        with self.assertRaisesRegex(ValueError, 'Unexpected files'):
            plan.prepare(plan.MAIN, self.published)
        self.assertEqual(plan.git('rev-parse', 'HEAD'), sha)

    def test_invalid_versions_and_reserved_tag_fail_closed(self):
        for bad in ['latest', 'v1.01.1', 'v1.0', 'v1.0.2-beta', 'v1.0.65536']:
            with self.assertRaises(ValueError):
                plan.version(bad)
        for ref in ['refs/heads/other', 'refs/tags/v1.7.9']:
            with self.assertRaises(ValueError):
                plan.prepare(ref, self.published)
        plan.git('tag', 'v1.8.1')
        Path('rust/changed').write_text('change')
        self.commit('Reserved tag')
        with self.assertRaisesRegex(ValueError, 'already exists'):
            plan.prepare(plan.MAIN, self.published)
        plan.LOCK.write_text('package = []')
        with self.assertRaisesRegex(ValueError, 'must agree'):
            plan.prepare(plan.MAIN, self.published)
