use std::{
    ffi::OsStr,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::ffi::OsStrExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn openrouter_key_startup_validation_is_optional_and_redacted() {
    // Port validation stops startup before it accesses persistent state or starts the runtime.
    const PROVIDER_KEY: &str = "ZEROCLAW_providers__models__openrouter__default__api_key";
    const KEY_ERROR: &str = "Invalid ZEROCLAW_providers__models__openrouter__default__api_key";
    const PORT_ERROR: &str = "PORT must be nonzero";

    for (label, variable, key, expected_error) in [
        ("absent", PROVIDER_KEY, None, PORT_ERROR),
        (
            "valid",
            PROVIDER_KEY,
            Some(b"fixture-private-key".as_slice()),
            PORT_ERROR,
        ),
        ("empty", PROVIDER_KEY, Some(b"".as_slice()), KEY_ERROR),
        (
            "preformatted",
            PROVIDER_KEY,
            Some(b"Bearer fixture-private-key".as_slice()),
            KEY_ERROR,
        ),
        (
            "non-Unicode",
            PROVIDER_KEY,
            Some(b"fixture-private-key\xff".as_slice()),
            KEY_ERROR,
        ),
        (
            "unrelated environment variable",
            "OPENROUTER_API_KEY",
            Some(b"Bearer fixture-private-key".as_slice()),
            PORT_ERROR,
        ),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_heimdall-launcher"));
        command
            .env_clear()
            .env("TELEGRAM_OWNER_ID", "1001")
            .env("TELEGRAM_BOT_TOKEN", "123456:fixture_telegram_token")
            .env(
                "HEIMDALL_AGENTMAIL_WEBHOOK_SECRET",
                "whsec_MDEyMzQ1Njc4OWFiY2RlZg==",
            )
            .env(
                "HEIMDALL_AGENTMAIL_GATEWAY_TOKEN",
                "fixture_agentmail_gateway_token_012345",
            )
            .env("PORT", "0");
        if let Some(key) = key {
            command.env(variable, OsStr::from_bytes(key));
        }
        let output = command.output().unwrap();
        assert!(!output.status.success(), "{label}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("fixture-private-key"), "{label}");
        assert!(stderr.contains(expected_error), "{label}: {stderr}");
        assert!(output.stdout.is_empty(), "{label}");
    }
}

#[test]
fn recovery_starts_without_credentials_and_only_exposes_labeled_health() {
    #[cfg(target_os = "linux")]
    assert_eq!(
        unsafe { libc::geteuid() },
        0,
        "Linux startup tests require root builder"
    );
    let reservation = TcpListener::bind("[::1]:0").unwrap();
    let port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let mut process = Process(
        Command::new(env!("CARGO_BIN_EXE_heimdall-launcher"))
            .env_clear()
            .env("HEIMDALL_RECOVERY", "1")
            .env("PORT", port.to_string())
            // Invalid secrets must not be read or validated in recovery mode.
            .env("GITHUB_TOKEN", "synthetic-invalid-secret")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    for (path, status, body) in [
        ("/health", "200 OK", "recovery\n"),
        ("/", "503 Service Unavailable", "bot offline: recovery\n"),
    ] {
        let reply = request(port, path, &mut process, deadline);
        assert!(reply.starts_with(&format!("HTTP/1.1 {status}")));
        assert!(reply.ends_with(body));
        assert!(!reply.contains("synthetic-invalid-secret"));
    }
}

// The recovery listener is a short-lived child on a reserved loopback port, and
// a kernel-level transport race can reset the connection before the request is
// read. Retry the whole request while the deadline holds; a listener that never
// replies still fails this test.
fn request(port: u16, path: &str, process: &mut Process, deadline: Instant) -> String {
    loop {
        let failure = match exchange(port, path, process, deadline) {
            Ok(reply) if !reply.is_empty() => return reply,
            Ok(_) => "closed without a reply".to_string(),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::BrokenPipe
                ) =>
            {
                format!("reset the connection: {error}")
            }
            Err(error) => panic!("recovery request {path} failed: {error}"),
        };
        if let Some(status) = process.0.try_wait().unwrap() {
            panic!("recovery exited with {status} while answering {path}");
        }
        assert!(Instant::now() < deadline, "recovery {failure} on {path}");
    }
}

fn exchange(port: u16, path: &str, process: &mut Process, deadline: Instant) -> io::Result<String> {
    let mut stream = connect(port, process, deadline);
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n")?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

fn connect(port: u16, process: &mut Process, deadline: Instant) -> TcpStream {
    loop {
        if let Ok(stream) = TcpStream::connect(("::1", port)) {
            return stream;
        }
        assert!(
            process.0.try_wait().unwrap().is_none(),
            "recovery exited before health"
        );
        assert!(Instant::now() < deadline, "recovery failed to listen");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn storage_capacity_is_reported_on_stdout() {
    if std::env::var_os("HEIMDALL_STORAGE_REPORT_FIXTURE").is_some() {
        heimdall_launcher::startup::report_storage("/");
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "storage_capacity_is_reported_on_stdout",
            "--nocapture",
        ])
        .env("HEIMDALL_STORAGE_REPORT_FIXTURE", "1")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("Storage /: total_bytes="));
    assert!(!stderr.contains("Storage /:"));
}
