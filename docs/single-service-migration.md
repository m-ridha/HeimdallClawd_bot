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

1. Quiesce all agent SQLite writers before downloading `heimdall-data`: preferably put
   the main service into recovery mode (`HEIMDALL_RECOVERY=1`, so ZeroClaw does not
   start and no SQLite writers are running). If taking online snapshots instead of
   entering recovery mode, save each SQLite-consistent `.backup` file (`sqlite3 <db>
   ".backup <dest>"` for each active SQLite database under `/data/zeroclaw/data/`,
   such as `memory/brain.db`, `sessions/sessions.db`, `knowledge.db`,
   `control_plane.db`, and `devices.db`) into a private staging directory on the
   `/data` volume (for example `/data/zeroclaw/backups/sqlite-<timestamp>/`, mode
   `0700`, owned by `heimdall`) so `railway volume files download` includes them.
   Because live database files and their `-wal`/`-shm` companions can change while a
   download runs outside recovery mode, **restore from those `.backup` snapshot
   files (and discard live `-wal`/`-shm` sidecars)** rather than the live database
   files. If a retired executor workspace still exists, pause operator jobs and
   scheduled work that write to it as well. Do not clear event ledgers or replay
   reserved/uncertain email admissions.
2. Download a private backup of `heimdall-data` outside this repository using Railway
   CLI 5.68.0 (`railway volume files download --help`, selecting explicit project,
   environment and volume IDs) into a new private local directory. Verify download
   completeness and regular-file checksums; never print file contents or upload
   backups to Actions/release assets. If you created an on-volume staging
   directory in Step 1, delete it only after verifying the downloaded local backup.
3. **Migration-only (skip once the retired executor volume has been removed):** if
   migrating an environment where the old executor workspace volume still exists,
   separately download its workspace files to a private local directory with
   `railway volume files download` and inspect symlinks, file modes, total bytes,
   names and regular-file checksums before importing.
4. **Migration-only (skip when no retired executor workspace exists):** import
   reviewed executor workspace files into
   `/data/zeroclaw/agents/primary/workspace` (not the old `/data/workspace`), first
   into a separate migration directory rather than overwriting collisions. Preserve
   existing destination files and managed instructions.
5. **Migration-only (skip when no retired executor workspace exists):** upload
   reviewed files using `railway volume files upload`, or transfer a private
   verified archive and extract it through the service console. Do not extract
   arbitrary absolute/traversal paths. Restore service ownership (UID/GID 1000) for
   imported project files only after checking their paths; do not recursively chown
   the whole volume or follow symlinks.
6. Verify checksums in the destination (when migrating or restoring) and retain the
   independent private backup. Where a retired volume is still being migrated, leave
   it intact until the new service and required files are tested; afterwards exit
   `HEIMDALL_RECOVERY=1` if enabled.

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
