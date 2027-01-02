"""Guard the native-test compiler cache against release-only inputs."""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]


class NativeTestCacheTests(unittest.TestCase):
    def test_contract_compilation_is_stable_and_execution_is_still_required(self):
        dockerfile = (ROOT / 'deploy/bot/Dockerfile').read_text()
        compiled = dockerfile.split('FROM runtime-source AS native-test-compile\n', 1)[1].split('\nFROM ', 1)[0]
        executed = dockerfile.split('FROM native-test-compile AS runtime-build\n', 1)[1].split('\nFROM ', 1)[0]
        for volatile in ['COPY prebuilt/', '--from=launcher-validation', 'COPY deploy/bot/config.template.toml']:
            self.assertNotIn(volatile, compiled)
            self.assertIn(volatile, executed)
        compile_commands = [line.strip().removeprefix('RUN ').removeprefix('&& ').removesuffix(' \\') for line in compiled.splitlines() if 'cargo test ' in line]
        run_commands = [line.strip().removeprefix('RUN ').removeprefix('&& ').removesuffix(' \\') for line in executed.splitlines() if 'cargo test ' in line]
        self.assertEqual(len(compile_commands), 12)
        self.assertIn('cargo test --locked -p zeroclaw-runtime --no-default-features --features tools-external,tool-project-intel,browser-native --lib heimdall_read_skill --no-run', compile_commands)
        self.assertIn('cargo test --locked -p zeroclaw-log --test heimdall_tool_privacy --no-run', compile_commands)
        self.assertIn('cargo test --locked -p zeroclaw-observability --no-default-features --features observability-otel --lib heimdall_otel --no-run', compile_commands)
        self.assertIn('cargo test --locked -p zeroclaw-providers --lib heimdall --no-run', compile_commands)
        gateway_compile = 'cargo test --locked -p zeroclaw-gateway --no-default-features --lib --no-run'
        gateway_run = (
            'cargo test --locked -p zeroclaw-gateway --no-default-features --lib -- '
            'heimdall '
            'request_is_local_respects_forwarded_headers_for_admin_routes '
            'request_is_local_matches_rate_limit_loopback_exemption '
            'pair_code_never_returns_the_code_even_to_a_loopback_caller '
            'authoring_cancel_rejects_remote_client_behind_trusted_loopback_proxy '
            'authoring_cancel_rejects_forwarded_loopback_with_loopback_peer '
            'authoring_cancel_rejects_forwarded_loopback_with_remote_peer '
            'loopback_caller_with_a_valid_token_keeps_its_authenticated_identity'
        )
        self.assertIn(gateway_compile, compile_commands)
        self.assertIn(gateway_run, run_commands)
        self.assertIn('cargo test --locked -p zeroclaw-channels --no-default-features --features channel-telegram,channel-acp-server --lib heimdall --no-run', compile_commands)
        self.assertIn('cargo test --locked -p zeroclaw-config --no-default-features --features schema-export --lib heimdall --no-run', compile_commands)
        self.assertIn('cargo test --locked -p zeroclaw-channels --no-default-features --features channel-telegram --test heimdall_logging --test heimdall_transcription --no-run', compile_commands)
        self.assertIn('COPY deploy/tests/browser-output.rs crates/zeroclaw-tools/tests/heimdall_browser_output.rs', compiled)
        self.assertIn('COPY deploy/tests/browser-navigation.rs crates/zeroclaw-tools/tests/heimdall_browser_navigation.rs', compiled)
        self.assertTrue(any('--test heimdall_browser_navigation' in command for command in compile_commands))
        self.assertIn('cargo test --locked -p zeroclaw-tools --no-default-features --features browser-native --lib heimdall --no-run', compile_commands)
        self.assertTrue(any('--test heimdall_browser_output' in command for command in compile_commands))
        self.assertTrue(all(command.endswith(' --no-run') for command in compile_commands))
        self.assertEqual(
            [gateway_run if command == gateway_compile else command.removesuffix(' --no-run') for command in compile_commands],
            run_commands,
        )
        self.assertIn('&& touch /contract-passed', executed)
        workflow = (ROOT / '.github/workflows/build.yml').read_text()
        self.assertIn('no-cache-filters: runtime-build', workflow)
        self.assertNotIn('no-cache: true', workflow)

    def test_eager_skill_patch_is_applied_before_native_contract_compilation(self):
        dockerfile = (ROOT / 'deploy/bot/Dockerfile').read_text()
        # Inspect runtime-source explicitly: applying a patch in a later stage
        # would leave the cached native test binaries testing unpatched code.
        source = dockerfile.split(' AS runtime-source\n', 1)[1].split('\nFROM ', 1)[0]
        copy = 'COPY deploy/bot/patches/eager-read-skill.patch /tmp/eager-read-skill.patch'
        apply = 'patch --fuzz=0 -p1 < /tmp/eager-read-skill.patch'
        self.assertEqual(source.count(copy), 1)
        self.assertEqual(source.count(apply), 1)
        self.assertLess(source.index(copy), source.index(apply))
        self.assertIn('FROM runtime-source AS native-test-compile', dockerfile)
        self.assertIn('eager-read-skill.patch', (ROOT / 'deploy/bot/NOTICE.md').read_text())

    def test_openrouter_model_cooldown_patch_is_applied_before_native_contract_compilation(self):
        dockerfile = (ROOT / 'deploy/bot/Dockerfile').read_text()
        source = dockerfile.split(' AS runtime-source\n', 1)[1].split('\nFROM ', 1)[0]
        copy = 'COPY deploy/bot/patches/openrouter-model-cooldown.patch /tmp/openrouter-model-cooldown.patch'
        apply = 'patch --fuzz=0 -p1 < /tmp/openrouter-model-cooldown.patch'
        self.assertEqual(source.count(copy), 1)
        self.assertEqual(source.count(apply), 1)
        self.assertLess(source.index(copy), source.index(apply))
        self.assertIn('FROM runtime-source AS native-test-compile', dockerfile)
        self.assertIn('openrouter-model-cooldown.patch', (ROOT / 'deploy/bot/NOTICE.md').read_text())

    def test_pr_checks_workflow_stays_portable_read_only_and_sha_pinned(self):
        workflow_path = ROOT / '.github/workflows/pr-checks.yml'
        self.assertTrue(workflow_path.is_file())
        workflow = workflow_path.read_text()

        self.assertIn('pull_request:', workflow)
        self.assertIn('contents: read', workflow)
        self.assertNotIn(': write', workflow)
        self.assertNotIn('secrets.', workflow)
        self.assertNotIn('docker ', workflow)
        self.assertNotIn('build.yml', workflow)
        self.assertNotIn('--test linux', workflow)
        self.assertNotIn('--test child_policy', workflow)

        uses_refs = re.findall(r'^\s*-?\s*uses:\s*([^\s#]+)', workflow, flags=re.MULTILINE)
        self.assertTrue(uses_refs)
        for ref in uses_refs:
            self.assertRegex(ref, r'^[^@]+@[0-9a-f]{40}$')

        for expected in [
            'cargo fmt --manifest-path launcher/Cargo.toml -- --check',
            'cargo clippy --locked --manifest-path launcher/Cargo.toml --all-targets -- -D warnings',
            'cargo test --locked --manifest-path launcher/Cargo.toml',
            'unittest discover -s tools/tests',
            'tools/verify-clean-tree.py',
            'git diff --check',
        ]:
            self.assertIn(expected, workflow)
