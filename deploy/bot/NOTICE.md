# Notice

The build uses ZeroClaw v0.9.0, revision 6c78ba59bce6a3d5079cf0c0310488770e264ad4,
from <https://github.com/zeroclaw-labs/zeroclaw>, distributed under MIT OR
Apache-2.0. Both upstream license files accompany the deployment recipe and
release package. The immutable archive checksum and build features live in
runtime.lock.json; Dockerfile verifies the archive and applies patches with zero
fuzz before compilation.

## Native behavior and retained patches

Subscription authentication, provider integration, channel routing, SQLite
sessions, typed transcription, WIT interface paths, MCP, local skill execution,
Wasmtime/TLS advisory updates and browser automation use upstream features.
Upstream v0.9.0 retains the Wasmtime and TLS/crypto advisory fixes (RUSTSEC-2026-0375
through 0379, 0381 through 0383, 0385 and 0386), so the former `security-dependencies`
patch is retired. The single-service model does not
need the former remote-skills or native-child patches. General commands have
explicitly approved root access; narrow integration profiles do not confine them.
The browser-output patch adds DNS-pinned HTTP fetching with validation on every
redirect, restricted offline Lynx rendering, bounded input/output and child cleanup.
The narrow skills installer uses a launcher-created registry directory within the
existing Landlock profile.

| Patch | Contract not replaced by native configuration |
| --- | --- |
| tool-log-privacy.patch | Remove raw legacy tool arguments/results at the logging boundary and enforce the tool-I/O opt-out before terminal, broadcast, export and persistence. The optional OTel observer applies the same tool denylist before content processing. Tool execution and conversation history remain unchanged. |
| telegram-startup.patch | Retry only explicit Telegram command-menu size rejections with a shrinking menu; bound polling requests and report transport categories without secret URLs or raw error bodies. |
| private-telegram.patch | Reject non-private Telegram updates before callback/media processing, in addition to account allowlisting. Reject non-private media groups in key extraction and album parsing before buffering, downloading or dispatching turns. |
| http-secret-origins.patch | Bind each named GitHub, AgentMail and OpenRouter (`openrouter_key`) credential to its exact HTTPS origin before resolving it. General domain allowlists do not provide per-secret binding. |
| http-diagnostics.patch | Provide bounded, sanitized actionable HTTP status/category diagnostics without enabling payload logging. |
| openrouter-model-cooldown.patch | Scope OpenRouter same-alias `fallback_models` rate-limit cooldowns per pinned model so one upstream HTTP 429 fails over across the remaining fallback models instead of skipping the whole chain, while keeping alias-scoped dispatch attribution and terminal auth short-circuiting. |
| acp-pairing-revocation.patch | Bind ACP and chat WebSockets to the authenticated token hash, close them on device or global revocation, and recheck live membership when dispatching queued requests, publishing sessions and admitting turns. Cancel admitted turns through native transcript persistence. |
| eager-read-skill.patch | Keep `read_skill` in `EAGER_BUILTINS` when `deferred_builtin_tools` is enabled so `prompt_injection_mode = "compact"` does not fall back to inlining full `SKILL.md` bodies into the system prompt. |
| gateway-admin-auth.patch | Treat trusted-proxy requests as remote, requiring current paired authentication and remote-admin policy; proxy loopback must not grant local CLI authority. |
| sop-workshop-guidance.patch | Correct action-specific parameters and required Markdown syntax without echoing rejected procedure content. Native validation and explicit application remain unchanged. |
| responses-tool-history.patch | Reconcile retained calls/results, supply unknown-outcome errors for missing outputs and avoid retrying rejected history shapes across OpenAI Responses/Codex. Never rerun tools or rewrite stored sessions. |
| browser-navigation.patch | Validate open URLs before backend dispatch. Force native Chromium HTTP(S)/WebSocket traffic through a local proxy that checks domains, the configured `security.nat64_prefixes` translations and resolved addresses before dialing the pinned socket; disable implicit loopback bypass and direct UDP. |
| browser-output.patch | Validate each HTTP redirect and pin connections to the checked addresses without proxies. Render fetched content through restricted offline Lynx; reject links/w3m. Bound fetched input and rendered stdout to 500,000 bytes and kill the child on overflow, timeout or cancellation. Upstream hands network access to the external browser and only checks the initial URL. |

AgentMail uses native /sop/* admission and the background SOP driver. Synchronous
/webhook keeps its ordinary upstream timeout; no timeout patch is needed.

Remove a patch only after a tested upstream replacement covers its contract.
Configuration, retries or extra logging do not substitute for missing behavior.
Artifact provenance retains patch hashes; source and tests stay in the tagged
repository rather than the runtime-only Railway upload.

Browser-output regressions are compiled and executed from `deploy/tests/browser-output.rs` in the native Linux contract stage. They cover redirect destination checks, DNS pinning, relative redirects, offline rendering without subrequests, redirect/input limits, backend rejection, concurrent stdin/output, the exact stdout limit, overflow with stderr held open, timeout and cancellation cleanup. The skills bootstrap test uses a local Git fixture; no external registry or credentials are needed.

Browser-navigation regressions run against real Chromium in `deploy/tests/browser-navigation.rs`, covering allowed navigation, denied loopback redirects, subresources and click navigation. Patch-local tests cover dispatch validation, HTTP/CONNECT rejection, DNS answer validation, configured NAT64 translation rejection and constructor retention, per-request routing and proxy cancellation.

ACP and chat WebSocket revocation regressions are patch-local native tests in pairing, ACP orchestration and gateway modules. They cover every token carrier, device/global revocation, unrelated device continuity, buffered and waiting requests, and durable cancellation of an active turn. The contract stage enables `channel-acp-server` when running the channels tests.
