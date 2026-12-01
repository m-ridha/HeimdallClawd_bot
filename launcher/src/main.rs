use heimdall_launcher::config::{
    configured_model, github_authorization, openrouter_authorization, parse_allowed_ids,
    render_config, secret_overrides,
};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};
const STATE: &str = "/data/zeroclaw";
const RUNTIME: &str = "/usr/local/bin/zeroclaw";
fn fail(message: &str) -> io::Error {
    io::Error::other(message)
}
#[cfg(target_os = "linux")]
fn prepare_identity() -> io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: geteuid only queries the current effective identity.
    if unsafe { libc::geteuid() } != 0 {
        return Err(fail(
            "Launcher requires the container root identity for initialization",
        ));
    }
    // SAFETY: static NUL-terminated path; flags reject a symlink and request a directory.
    let raw = unsafe {
        libc::open(
            c"/data".as_ptr(),
            libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful open returned a new owned descriptor.
    let root = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: root owns a live directory descriptor; fixed owner/mode values.
    if unsafe { libc::fchown(root.as_raw_fd(), 0, 0) } != 0
        || unsafe { libc::fchmod(root.as_raw_fd(), 0o755) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: live parent descriptor and static NUL-terminated child name.
    if unsafe { libc::mkdirat(root.as_raw_fd(), c"zeroclaw".as_ptr(), 0o700) } != 0
        && io::Error::last_os_error().raw_os_error() != Some(libc::EEXIST)
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: live parent descriptor and static name; flags reject symlinks.
    let raw = unsafe {
        libc::openat(
            root.as_raw_fd(),
            c"zeroclaw".as_ptr(),
            libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful openat returned a new owned descriptor.
    let state = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: state owns a live directory descriptor; fixed runtime owner and private mode.
    if unsafe { libc::fchown(state.as_raw_fd(), 1000, 1000) } != 0
        || unsafe { libc::fchmod(state.as_raw_fd(), 0o700) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    for name in [
        c"config.toml",
        c"auth-profiles.json",
        c"agentmail-state.json",
    ] {
        // SAFETY: state is a live directory descriptor; static name; flags reject symlinks.
        let raw = unsafe {
            libc::openat(
                state.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDWR | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if raw >= 0 {
            // SAFETY: successful openat returned a new owned descriptor.
            let file = unsafe { OwnedFd::from_raw_fd(raw) };
            let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
            // SAFETY: valid descriptor and pointer to stat structure.
            if unsafe { libc::fstat(file.as_raw_fd(), st.as_mut_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: fstat succeeded, so stat buffer is initialized.
            let st = unsafe { st.assume_init() };
            if (st.st_mode & libc::S_IFMT) != libc::S_IFREG {
                return Err(fail("State file must be a regular file"));
            }
            // SAFETY: file owns a live regular file descriptor; fixed runtime owner and private mode.
            if unsafe { libc::fchown(file.as_raw_fd(), 1000, 1000) } != 0
                || unsafe { libc::fchmod(file.as_raw_fd(), 0o600) } != 0
            {
                return Err(io::Error::last_os_error());
            }
        } else {
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::ENOENT) {
                return Err(err);
            }
        }
    }
    drop_runtime_identity()
}
#[cfg(target_os = "linux")]
fn drop_runtime_identity() -> io::Result<()> {
    // SAFETY: called before starting threads; discard supplementary groups and
    // irreversibly adopt the image's fixed, unprivileged runtime identity.
    if unsafe { libc::setgroups(0, std::ptr::null()) } != 0
        || unsafe { libc::setgid(1000) } != 0
        || unsafe { libc::setuid(1000) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn prepare_identity() -> io::Result<()> {
    Err(fail("Production launcher requires Linux"))
}
fn atomic_write(path: &Path, content: &str) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    // Exclusive creation plus retries tolerates files left by interrupted boots.
    let (temp, mut file) = (0..100)
        .find_map(|attempt| {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos();
            let temp = path.with_extension(format!("tmp-{}-{nonce}-{attempt}", std::process::id()));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp)
            {
                Ok(file) => Some(Ok((temp, file))),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
                Err(error) => Some(Err(error)),
            }
        })
        .unwrap_or_else(|| {
            Err(io::Error::other(
                "Cannot create configuration temporary file",
            ))
        })?;
    if let Err(error) = file
        .write_all(content.as_bytes())
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&temp, path))
    {
        let _ = fs::remove_file(temp);
        return Err(error);
    }
    fs::File::open(
        path.parent()
            .ok_or_else(|| fail("Configuration parent missing"))?,
    )?
    .sync_all()?;
    Ok(())
}
fn runtime(vars: &[(String, String)]) -> Command {
    let mut command = Command::new(RUNTIME);
    command
        .env("HOME", STATE)
        .env("ZEROCLAW_CONFIG_DIR", STATE)
        .env_remove("ZEROCLAW_DATA_DIR")
        .env_remove("HEIMDALL_GITHUB_AUTHORIZATION")
        .env_remove("HEIMDALL_OPENROUTER_AUTHORIZATION")
        .envs(vars.iter().cloned());
    command
}
fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--refresh-skills") {
        #[cfg(target_os = "linux")]
        // SAFETY: geteuid only queries this process's effective identity.
        if unsafe { libc::geteuid() } == 0 {
            drop_runtime_identity()?;
        }
        let path = Path::new(STATE).join("config.toml");
        let previous = heimdall_launcher::skill_bundles::read_config(&path)?
            .ok_or_else(|| fail("Runtime configuration is missing; start Heimdall first"))?;
        let updated =
            heimdall_launcher::skill_bundles::attach(&previous, Some(&previous)).map_err(fail)?;
        atomic_write(&path, &updated)?;
        println!("Skill bundles assigned to primary; use authenticated /admin/reload to activate");
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--gemini-login") {
        #[cfg(target_os = "linux")]
        // SAFETY: geteuid only queries this process's effective identity.
        if unsafe { libc::geteuid() } == 0 {
            drop_runtime_identity()?;
        }
        return heimdall_launcher::gemini_auth::run_interactive(Path::new(STATE));
    }
    if std::env::args().nth(1).as_deref() == Some("--mail-mcp") {
        return heimdall_launcher::agentmail::serve_mcp();
    }
    if std::env::args().nth(1).as_deref() == Some("--skills-mcp") {
        return heimdall_launcher::skills_mcp::serve();
    }
    if std::env::args().nth(1).as_deref() == Some("--transfer-mcp") {
        return heimdall_launcher::transfer_mcp::serve();
    }
    if std::env::args().nth(1).as_deref() == Some("--codespace-mcp") {
        return heimdall_launcher::codespace_mcp::serve();
    }
    // Recovery must precede secret reads, identity initialization and all writes.
    if std::env::args().nth(1).is_none() {
        let recovery = match std::env::var("HEIMDALL_RECOVERY") {
            Ok(value) => value,
            Err(std::env::VarError::NotPresent) => "0".into(),
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(fail("Invalid HEIMDALL_RECOVERY"));
            }
        };
        if heimdall_launcher::startup::recovery_enabled(Some(&recovery))? {
            let port: u16 = std::env::var("PORT")
                .unwrap_or_else(|_| "3888".into())
                .parse()
                .map_err(|_| fail("Invalid PORT"))?;
            if port == 0 {
                return Err(fail("PORT must be nonzero"));
            }
            #[cfg(target_os = "linux")]
            drop_runtime_identity()?;
            heimdall_launcher::startup::report_storage("/data");
            return heimdall_launcher::startup::serve_recovery(port);
        }
    }
    let owner =
        std::env::var("TELEGRAM_OWNER_ID").map_err(|_| fail("TELEGRAM_OWNER_ID is required"))?;
    let allowed = std::env::var("TELEGRAM_ALLOWED_USER_IDS").ok();
    let ids = parse_allowed_ids(&owner, allowed.as_deref()).map_err(fail)?;
    let model = configured_model().map_err(fail)?;
    let config = render_config(&ids, &model).map_err(fail)?;
    if std::env::args().nth(1).as_deref() == Some("--render-config") {
        print!("{config}");
        return Ok(());
    }
    let token =
        std::env::var("TELEGRAM_BOT_TOKEN").map_err(|_| fail("TELEGRAM_BOT_TOKEN is required"))?;
    let mut vars = secret_overrides(&token).map_err(fail)?;
    let mail_settings = heimdall_launcher::agentmail::Settings::from_env()?;
    match std::env::var("GITHUB_TOKEN") {
        Ok(token) => vars.push((
            "HEIMDALL_GITHUB_AUTHORIZATION".into(),
            github_authorization(&token).map_err(fail)?,
        )),
        Err(std::env::VarError::NotPresent) => {}
        Err(std::env::VarError::NotUnicode(_)) => return Err(fail("Invalid GITHUB_TOKEN")),
    }
    match std::env::var("ZEROCLAW_providers__models__openrouter__default__api_key") {
        Ok(key) => vars.push((
            "HEIMDALL_OPENROUTER_AUTHORIZATION".into(),
            openrouter_authorization(&key).map_err(fail)?,
        )),
        Err(std::env::VarError::NotPresent) => {}
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(fail(
                "Invalid ZEROCLAW_providers__models__openrouter__default__api_key",
            ));
        }
    }
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "3888".into())
        .parse()
        .map_err(|_| fail("Invalid PORT"))?;
    if port == 0 {
        return Err(fail("PORT must be nonzero"));
    }
    heimdall_launcher::startup::report_storage("/data");
    prepare_identity()?;
    let config_path = Path::new(STATE).join("config.toml");
    let previous = heimdall_launcher::skill_bundles::read_config(&config_path)?;
    let config =
        heimdall_launcher::skill_bundles::attach(&config, previous.as_deref()).map_err(fail)?;
    atomic_write(&config_path, &config)?;
    let workspace = Path::new(STATE).join("agents/primary/workspace");
    fs::create_dir_all(&workspace)?;
    for directory in [
        "shared/sops",
        "shared/plugins",
        "shared/skills/managed",
        // Landlock opens this directory before the restricted child starts.
        "data/skills-registry",
    ] {
        fs::create_dir_all(Path::new(STATE).join(directory))?;
    }
    heimdall_launcher::instructions::sync(&workspace)?;
    let profile = Path::new(STATE).join("auth-profiles.json");
    if !profile.is_file() {
        return Err(fail(
            "ChatGPT sign-in required: run gosu heimdall zeroclaw auth login --config-dir /data/zeroclaw --model-provider openai-codex --device-code in Railway terminal",
        ));
    }
    // Native refresh rejects missing/wrong-provider profiles and unusable tokens.
    // Capture all diagnostics privately: OAuth errors can contain credentials.
    let mut auth = Command::new(RUNTIME);
    heimdall_launcher::startup::configure_auth(&mut auth, STATE);
    heimdall_launcher::startup::validate_auth(
        auth.args(["auth", "refresh", "--model-provider", "openai-codex"]),
        heimdall_launcher::startup::AUTH_TIMEOUT,
    )?;
    println!(
        "HeimdallClawd: ZeroClaw 0.9.0; {} allowed Telegram user(s); native networked workspace; sudo root access; port {port}",
        ids.len()
    );
    use std::os::unix::process::CommandExt;
    if let Some(settings) = mail_settings {
        return heimdall_launcher::agentmail::supervise(runtime(&vars), port, settings);
    }
    Err(heimdall_launcher::startup::configure_daemon(&mut runtime(&vars), port).exec())
}

#[cfg(test)]
mod tests {
    #[test]
    fn config_write_preserves_unrelated_stale_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let stale = path.with_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&stale, "interrupted").unwrap();
        super::atomic_write(&path, "first").unwrap();
        super::atomic_write(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "second");
        assert_eq!(std::fs::read_to_string(stale).unwrap(), "interrupted");
    }
}
