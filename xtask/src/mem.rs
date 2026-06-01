//! Steady-state memory measurement. Launches the release binary normally (real
//! window, so renderer + GPU subprocesses exist), lets it settle, then sums RSS
//! across every process whose name contains "rustyteams". Requires a display —
//! local-only, never run in CI. Informational only.

use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use sysinfo::{ProcessesToUpdate, System};

const SETTLE_SECS: u64 = 8;

pub fn run() -> ExitCode {
    let exe = if cfg!(windows) {
        "target/release/rustyteams.exe"
    } else {
        "target/release/rustyteams"
    };
    if !std::path::Path::new(exe).exists() {
        eprintln!("{exe} not found — run `make release` first.");
        return ExitCode::FAILURE;
    }

    let mut child = match Command::new(exe).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("failed to launch {exe}: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("launched pid {}; settling {SETTLE_SECS}s…", child.id());
    thread::sleep(Duration::from_secs(SETTLE_SECS));

    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let mut total_bytes: u64 = 0;
    let mut count = 0u32;
    for process in sys.processes().values() {
        let name = process.name().to_string_lossy().to_ascii_lowercase();
        if name.contains("rustyteams") {
            total_bytes += process.memory(); // bytes (sysinfo >= 0.30)
            count += 1;
        }
    }

    let _ = child.kill();
    let _ = child.wait();

    if count == 0 {
        eprintln!("no rustyteams processes found — did the app launch with a display?");
        return ExitCode::FAILURE;
    }

    let mib = total_bytes as f64 / (1024.0 * 1024.0);
    println!("memory: {mib:.1} MiB across {count} process(es) (steady, after {SETTLE_SECS}s)");
    println!("  compare against perf/baselines.toml");
    ExitCode::SUCCESS
}
