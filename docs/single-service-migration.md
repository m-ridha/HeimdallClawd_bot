# Single-service migration

This release changes the trust model: native commands have internet access and
passwordless sudo root execution inside the credential-bearing agent container.
Every permitted account is a trusted operator. Root can change the bot and read
its credentials/state; pairing and private Telegram authorization remain required.
This document is a procedure, not evidence that production has been migrated.

## Resources

The current IaC (`railway.py`) configures an `8` vCPU / `8,000,000,000`-byte
RAM ceiling, one replica, sleeping disabled and the `5000`-MB `/data` volume
(`heimdall-data`). (Earlier Trial IaC started at 2 shared-vCPU / 1 GB RAM / 500 MB.)
Removing a service does not merge storage allowances. Free after Trial has lower compute
ceilings. The account's actual plan and Full/Limited Trial status need operator confirmation.
Limited Trial outbound restrictions cannot be bypassed by root or configuration.

Toolchains reside in image layers; project files use the persistent volume.
The Cargo cache uses ephemeral /tmp/cargo and is lost at container replacement;
other caches under HOME remain persistent. Large Rust builds or Chromium sessions
may exceed the available RAM/disk. Use one Cargo job and clean disposable caches;
never purge databases, sign-in or unknown files to free space. System installs made with sudo disappear
at container replacement; add durable OS dependencies to the Docker recipes.

References: [plans](https://docs.railway.com/pricing/plans),
[trial networking](https://docs.railway.com/pricing/free-trial),
[volumes](https://docs.railway.com/volumes/reference).

## Preserve files before retirement

1. Put the main service into recovery mode (`HEIMDALL_RECOVERY=1`, redeployed per
   [recovery](operations.md#authentication-and-storage-recovery)) before
   downloading `heimdall-data`. Recovery stops both ZeroClaw (all SQLite writers
   under `/data/zeroclaw/data/`) and AgentMail ingress (`agentmail-state.json`) so
   the volume download captures a consistent snapshot without requiring an
   installed `sqlite3` CLI or uncoordinated online copies. If a retired executor
   workspace still exists, pause operator jobs and scheduled work that write to it
   as well. Do not clear event ledgers or replay reserved/uncertain email
   admissions.
2. Download a private backup of `heimdall-data` outside this repository using Railway
   CLI 5.68.0 (`railway volume files download --help`, selecting explicit project,
   environment and volume IDs) into a new private local directory. Verify download
   completeness and regular-file checksums; never print file contents or upload
   backups to Actions/release assets.
3. **Migration-only (skip once the retired executor volume has been removed):** if
   migrating an environment where the old executor workspace volume still exists,
   separately download its workspace files to a private local directory with
   `railway volume files download` and inspect symlinks, file modes, total bytes,
   names and regular-file checksums before importing.
4. **Migration-only (skip when no retired executor workspace exists):** import
   reviewed executor workspace files toward `/data/zeroclaw/agents/primary/workspace`
   (not the old `/data/workspace`), staging them first into a fresh non-symlinked
   migration directory (for example,
   `/data/zeroclaw/agents/primary/workspace/migrated-executor-<timestamp>/`) rather
   than overwriting collisions.
5. **Migration-only (skip when no retired executor workspace exists):** upload
   reviewed files into that staging directory using `railway volume files upload`,
   or transfer a verified archive and extract it into that staging directory
   through the service console only after inspecting its manifest and rejecting
   any archive containing absolute paths, traversal paths (`..`), symlinks, or hard
   links (extracting without following existing destination links). Restore
   service ownership (`UID`/`GID 1000`) only for checked staged paths; do not
   recursively `chown` the whole volume or follow symlinks.
6. **Migration-only (skip when no retired executor workspace exists):** move or copy
   reviewed files from
   `/data/zeroclaw/agents/primary/workspace/migrated-executor-<timestamp>/` into
   `/data/zeroclaw/agents/primary/workspace` using no-clobber semantics (`mv -n` or
   `cp -n` after checking collisions without overwriting or following destination
   symlinks) so existing destination files, `USER.md`, and managed instructions
   (`TOOLS.md`, `IDENTITY.md`) are preserved. Resolve any colliding filenames
   manually before removing the empty staging directory.
7. Verify checksums of the placed files in `/data/zeroclaw/agents/primary/workspace`
   (if migrating) and retain the independent private backup. Exit recovery mode
   (`HEIMDALL_RECOVERY` removed or `0`, then redeployed so ZeroClaw and Telegram
   start) before testing the running service and required files; where a retired
   executor volume is still being migrated, leave it intact until those live
   checks succeed.

## One-time infrastructure transition

Historical note: the one-time IaC migration removed the old executor service and
temporarily retained its unattached volume as migration storage before removing that
retired volume declaration once migration finished; `.railway/railway.py` now declares
only `heimdallclawd` and `heimdall-data`. That original cutover could produce destructive
service/attachment changes, so the normal release workflow has no destructive override and
must not be weakened to force destructive plans through. If any plan proposes volume
deletion/shrinkage, stop and correct it.

Do not apply production infrastructure or delete live resources merely to test
this PR. After migration, retiring the retained volume is a separately reviewed
cleanup with explicit authorization and verified backups.

## Deploy and verify

Publish a new stable release only after the maintenance prerequisites and native
Linux validation succeed. Release packaging/deployment now requires only the
agent service ID. The existing sign-in, USER.md and session paths remain intact.
No backward-compatible executor endpoint, credentials or fallback is retained.

Verify Git/gh authentication without printing tokens, native read/write, internet
access, sudo -n id -u, all development-tool versions, browser navigation, Telegram
file round-trip, reminders, skills and SOP admission. Confirm state after restart.
Only then remove HEIMDALL_EXECUTOR_TOKEN/HEIMDALL_EXECUTOR_URL and stale native
workspace-MCP environment overrides from the agent, and the unused GitHub
production RAILWAY_EXECUTOR_SERVICE_ID variable. Avoid changing other secrets.

Never assume a failed/timeout mutation did nothing; inspect remote state before
retrying. A successful image build is not live migration or provider verification.
