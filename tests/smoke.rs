//! Headless smoke test: the real binary must initialize CEF and shut down
//! cleanly when RUSTYTEAMS_SMOKE is set (see src/app.rs).
//!
//! #[ignore]d by default: it needs the CEF runtime colocated with the binary
//! (`make build` syncs it into target/debug/) and a display on Linux (xvfb).
//! Run locally with:
//!     make build && cargo test --test smoke -- --ignored

use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

#[test]
#[ignore = "needs CEF runtime beside the binary + a display; runs in the smoke CI job"]
fn binary_starts_and_exits_cleanly() {
    let exe = env!("CARGO_BIN_EXE_rustyteams");

    let mut child = Command::new(exe)
        .env("RUSTYTEAMS_SMOKE", "1")
        .spawn()
        .expect("failed to spawn rustyteams");

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match child.try_wait().expect("try_wait failed") {
            Some(status) => {
                assert!(
                    status.success(),
                    "rustyteams exited with failure: {status:?}"
                );
                return;
            }
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("rustyteams did not exit within 30s under RUSTYTEAMS_SMOKE");
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}
