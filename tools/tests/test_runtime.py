"""Keep the upgraded runtime's build and deployment identity consistent."""
import json
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]


class RuntimePinTests(unittest.TestCase):
    def setUp(self):
        self.lock = json.loads((ROOT / 'deploy/bot/runtime.lock.json').read_text())

    def test_source_archive_is_the_reviewed_091_revision(self):
        self.assertEqual(self.lock['version'], '0.9.1')
        self.assertEqual(self.lock['revision'], '3dfe4a2932fcca1ba14b29137ecfdab5639ba048')
        self.assertEqual(
            self.lock['source_url'],
            'https://api.github.com/repos/zeroclaw-labs/zeroclaw/tarball/'
            '3dfe4a2932fcca1ba14b29137ecfdab5639ba048',
        )
        self.assertEqual(
            self.lock['source_sha256'],
            'b103db8485f5871468e16aeb5fb96b6db53b1e9822234e49bcd5ed05f106fed3',
        )

    def test_build_download_and_checksum_match_the_runtime_lock(self):
        dockerfile = (ROOT / 'deploy/bot/Dockerfile').read_text()
        downloads = re.findall(
            r'(https://api\.github\.com/repos/zeroclaw-labs/zeroclaw/tarball/\S+)'
            r' -o /tmp/runtime\.tar\.gz', dockerfile,
        )
        checksums = re.findall(
            r"echo '([0-9a-f]{64})  /tmp/runtime\.tar\.gz' \| sha256sum -c -",
            dockerfile,
        )
        self.assertEqual(downloads, [self.lock['source_url']])
        self.assertEqual(checksums, [self.lock['source_sha256']])

    def test_image_labels_notice_and_startup_report_the_pinned_runtime(self):
        dockerfile = (ROOT / 'deploy/bot/Dockerfile.artifact').read_text()
        for field in ['version', 'revision']:
            with self.subTest(field=field):
                labels = re.findall(r'io\.heimdall\.runtime\.' + field + r'="([^"]+)"', dockerfile)
                self.assertEqual(labels, [self.lock[field]])
        notice = (ROOT / 'deploy/bot/NOTICE.md').read_text()
        self.assertIn(
            f"ZeroClaw v{self.lock['version']}, revision {self.lock['revision']},",
            notice,
        )
        launcher = (ROOT / 'launcher/src/main.rs').read_text()
        self.assertEqual(
            re.findall(r'HeimdallClawd: ZeroClaw ([^;]+);', launcher),
            [self.lock['version']],
        )


if __name__ == '__main__':
    unittest.main()
