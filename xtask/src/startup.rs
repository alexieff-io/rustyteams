//! Startup-time measurement. Launches the release binary with RUSTYTEAMS_SMOKE
//! set (so it initializes CEF, reaches context-initialized, and exits) and
//! times wall-clock spawn -> exit over several iterations.
//!
//! Metric: time to bring up CEF and reach context-initialized. It EXCLUDES
//! Teams page first-paint (the smoke hook never opens a window). Informational
//! only — never fails the build.

use std::process::{Command, ExitCode};
use std::time::Instant;

const ITERATIONS: usize = 7;

pub fn run() -> ExitCode {
    let exe = release_binary();
    if !std::path::Path::new(&exe).exists() {
        eprintln!("{exe} not found — run `make release` first.");
        return ExitCode::FAILURE;
    }

    let mut samples_ms: Vec<u64> = Vec::with_capacity(ITERATIONS);
    for i in 0..ITERATIONS {
        let start = Instant::now();
        let status = Command::new(&exe).env("RUSTYTEAMS_SMOKE", "1").status();
        let elapsed = start.elapsed();
        match status {
            Ok(s) if s.success() => {
                let ms = elapsed.as_millis() as u64;
                samples_ms.push(ms);
                println!("run {:>2}: {ms} ms", i + 1);
            }
            Ok(s) => {
                eprintln!("run {} exited with failure: {s:?}", i + 1);
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("failed to launch {exe}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    samples_ms.sort_unstable();
    let min = samples_ms[0];
    let max = samples_ms[samples_ms.len() - 1];
    let median = samples_ms[samples_ms.len() / 2];
    println!("\nstartup (CEF bring-up -> context-initialized; excludes first-paint):");
    println!("  min={min} ms  median={median} ms  max={max} ms  (n={ITERATIONS})");
    println!("  compare against perf/baselines.toml");
    ExitCode::SUCCESS
}

fn release_binary() -> String {
    if cfg!(windows) {
        "target/release/rustyteams.exe".to_string()
    } else {
        "target/release/rustyteams".to_string()
    }
}
