# Functional & Performance Testing Harness Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the project's first automated tests — unit tests for the security-critical URL/allowlist logic plus a headless smoke test — and a `cargo xtask` performance harness (startup, memory, artifact-size) with a CI size gate.

**Architecture:** Unit tests live as in-module `#[cfg(test)]` blocks (reach private fns, no refactor). Finding #2's bypass cases are encoded as `#[ignore]`d "security target" tests. A `RUSTYTEAMS_SMOKE` env hook makes the real binary initialize CEF and exit cleanly without a window, which a `#[ignore]`d integration test drives. Performance tooling is a separate `xtask` workspace crate so its `sysinfo` dependency never touches the shipped app.

**Tech Stack:** Rust 2021, `cef` 146.7, `cargo` workspaces + `.cargo` alias, `sysinfo` 0.39 (xtask only), GitHub Actions, `make` (CEF runtime sync).

**Spec:** `docs/superpowers/specs/2026-05-29-testing-design.md`

---

## File structure

**Functional testing:**
- Modify: `src/browser.rs` — append `#[cfg(test)] mod tests` for `host_is_allowed`
- Modify: `src/handlers/request.rs` — append tests for `url_host`/`url_is_allowed` + finding-#2 contract
- Modify: `src/handlers/permission.rs` — append tests for `host_from_origin`
- Modify: `src/handlers/life_span.rs` — append tests for `url_host`/`is_url_allowed` + divergence note
- Modify: `src/app.rs` — `RUSTYTEAMS_SMOKE` hook in `on_context_initialized`
- Create: `tests/smoke.rs` — `#[ignore]`d integration test

**Performance tooling:**
- Modify: `Cargo.toml` — add `[workspace]`
- Create: `.cargo/config.toml` — `xtask` alias
- Create: `xtask/Cargo.toml`, `xtask/src/main.rs`, `xtask/src/size.rs`, `xtask/src/startup.rs`, `xtask/src/mem.rs`
- Create: `perf/size-budget.tsv`, `perf/baselines.toml`

**CI:**
- Modify: `.github/workflows/ci.yml` — add `smoke` job + `size` job

---

## Task 1: Unit tests for `host_is_allowed` (browser.rs)

**Files:**
- Modify: `src/browser.rs` (append at end of file)
- Test: same file (`#[cfg(test)] mod tests`)

- [ ] **Step 1: Write the tests**

Append to the very end of `src/browser.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::host_is_allowed;

    #[test]
    fn allows_apex_of_dotted_suffix() {
        assert!(host_is_allowed("microsoft.com"));
        assert!(host_is_allowed("office.com"));
        assert!(host_is_allowed("sharepoint.com"));
    }

    #[test]
    fn allows_subdomains() {
        assert!(host_is_allowed("teams.microsoft.com"));
        assert!(host_is_allowed("foo.sharepoint.com"));
        assert!(host_is_allowed("login.microsoftonline.com"));
    }

    #[test]
    fn allows_deep_subdomain() {
        assert!(host_is_allowed("a.b.c.microsoft.com"));
    }

    #[test]
    fn rejects_suffix_lookalikes() {
        // Leading-dot suffixes must NOT match a naked suffix.
        assert!(!host_is_allowed("evilmicrosoft.com"));
        assert!(!host_is_allowed("notmicrosoft.com"));
    }

    #[test]
    fn rejects_unrelated_hosts() {
        assert!(!host_is_allowed("example.com"));
        assert!(!host_is_allowed("evil.com"));
    }

    #[test]
    fn rejects_allowed_label_in_non_final_position() {
        // Contains "microsoft.com" but does not END with ".microsoft.com".
        assert!(!host_is_allowed("microsoft.com.evil.com"));
    }

    #[test]
    fn normalizes_case() {
        assert!(host_is_allowed("TEAMS.MICROSOFT.COM"));
    }

    #[test]
    fn strips_trailing_dot() {
        assert!(host_is_allowed("teams.microsoft.com."));
    }

    #[test]
    fn rejects_empty_host() {
        assert!(!host_is_allowed(""));
    }
}
```

- [ ] **Step 2: Run the tests, expect PASS**

Run: `make test` (sets `CEF_PATH` for the `cef` build script; plain `cargo test` fails to link without it).
Expected: the `browser::tests::*` tests appear and PASS. (`host_is_allowed` already exists and is `pub`.)

- [ ] **Step 3: Commit**

```bash
git add src/browser.rs
git commit -m "test: unit tests for host_is_allowed allowlist matching"
```

---

## Task 2: Unit tests for `url_host`/`url_is_allowed` + finding #2 contract (request.rs)

**Files:**
- Modify: `src/handlers/request.rs` (append at end)
- Test: same file

- [ ] **Step 1: Write the tests**

Append to the very end of `src/handlers/request.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::{url_host, url_is_allowed};

    #[test]
    fn extracts_host() {
        assert_eq!(
            url_host("https://teams.microsoft.com/foo?x=1"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn strips_port() {
        assert_eq!(
            url_host("https://teams.microsoft.com:443/"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn allows_teams_url() {
        assert!(url_is_allowed("https://teams.microsoft.com/"));
    }

    #[test]
    fn blocks_external_https() {
        assert!(!url_is_allowed("https://example.com/"));
    }

    // --- Finding #2 security contract ---------------------------------------
    // These assert the DESIRED secure verdict and currently FAIL because the
    // hand-rolled parser diverges from Chromium. They are #[ignore]d so CI
    // stays green. When finding #2 is fixed, delete the #[ignore] attributes
    // and make them pass. See ENGINEERING_AUDIT.md finding 2.

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_backslash_authority_confusion() {
        // Chromium treats '\' as an authority terminator → real host is evil.com.
        assert!(!url_is_allowed(r"http://evil.com\@teams.microsoft.com/"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_uppercase_scheme_external() {
        assert!(!url_is_allowed("HTTPS://evil.com/"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_leading_whitespace_external() {
        assert!(!url_is_allowed("  https://evil.com/"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_file_scheme() {
        assert!(!url_is_allowed("file:///etc/passwd"));
    }

    #[test]
    #[ignore = "security target — un-ignore when finding #2 is fixed"]
    fn blocks_data_scheme() {
        assert!(!url_is_allowed("data:text/html,<h1>phish</h1>"));
    }
}
```

- [ ] **Step 2: Run the tests, expect PASS (ignored ones skipped)**

Run: `make test`
Expected: the four non-ignored `request::tests::*` tests PASS; the five `blocks_*` tests show as `ignored`.

- [ ] **Step 3: Sanity-check that the ignored tests really do fail today**

Run: `make test -- --ignored` (or `CEF_PATH="$HOME/.local/share/cef" cargo test --ignored`)
Expected: the five `blocks_*` tests FAIL. This confirms they encode the *target*, not current behavior. Do NOT fix them — that is finding #2's job.

- [ ] **Step 4: Commit**

```bash
git add src/handlers/request.rs
git commit -m "test: url_host/url_is_allowed tests + finding-2 security contract (ignored)"
```

---

## Task 3: Unit tests for `host_from_origin` (permission.rs)

**Files:**
- Modify: `src/handlers/permission.rs` (append at end)
- Test: same file

- [ ] **Step 1: Write the tests**

Append to the very end of `src/handlers/permission.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::host_from_origin;

    #[test]
    fn extracts_origin_host() {
        assert_eq!(
            host_from_origin("https://teams.microsoft.com"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn lowercases_host() {
        assert_eq!(
            host_from_origin("https://TEAMS.MICROSOFT.COM"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn strips_port() {
        assert_eq!(
            host_from_origin("https://teams.microsoft.com:8080"),
            Some("teams.microsoft.com".to_string())
        );
    }

    #[test]
    fn none_when_no_host() {
        assert_eq!(host_from_origin("https://"), None);
    }
}
```

- [ ] **Step 2: Run the tests, expect PASS**

Run: `make test`
Expected: the four `permission::tests::*` tests PASS.

- [ ] **Step 3: Commit**

```bash
git add src/handlers/permission.rs
git commit -m "test: host_from_origin parsing tests"
```

---

## Task 4: Unit tests for `url_host`/`is_url_allowed` + divergence note (life_span.rs)

**Files:**
- Modify: `src/handlers/life_span.rs` (append at end)
- Test: same file

- [ ] **Step 1: Write the tests**

Append to the very end of `src/handlers/life_span.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::is_url_allowed;

    #[test]
    fn allows_teams_popup() {
        assert!(is_url_allowed("https://teams.microsoft.com/"));
    }

    #[test]
    fn blocks_external_popup() {
        assert!(!is_url_allowed("https://example.com/"));
    }

    // Divergence note (finding #7): unlike request.rs::url_is_allowed, which
    // blanket-allows non-http schemes, this copy has NO scheme guard and runs
    // the host check on everything. For a data: URL the two copies disagree —
    // request.rs returns true, life_span returns false. This test pins the
    // current life_span behavior and documents the divergence until finding #7
    // consolidates both into one classify_url.
    #[test]
    fn nonhttp_scheme_not_blanket_allowed_here() {
        assert!(!is_url_allowed("data:text/html,x"));
    }
}
```

- [ ] **Step 2: Run the tests, expect PASS**

Run: `make test`
Expected: the three `life_span::tests::*` tests PASS.

- [ ] **Step 3: Commit**

```bash
git add src/handlers/life_span.rs
git commit -m "test: life_span popup-allow tests + finding-7 divergence note"
```

---

## Task 5: `RUSTYTEAMS_SMOKE` exit hook (app.rs)

**Files:**
- Modify: `src/app.rs` (the `on_context_initialized` method, around line 83)

- [ ] **Step 1: Replace the method body + add a quit Task**

> **Root-cause note (corrected during implementation):** `on_context_initialized`
> fires *synchronously inside* `initialize()`, **before** `main()` reaches
> `run_message_loop()`. Calling `quit_message_loop()` directly from the hook is a
> no-op — there is no running loop to quit — so the app then blocks in
> `run_message_loop()` forever (verified: 30s hang, exit 124). Unlike
> `life_span.rs`, which calls `quit_message_loop()` from *within* the running
> loop, the hook must instead **post the quit onto the UI-thread task queue** so
> it executes the moment the loop starts pumping.

In `src/app.rs`, find:

```rust
        fn on_context_initialized(&self) {
            browser::create_main_window();
        }
```

Replace with:

```rust
        fn on_context_initialized(&self) {
            // Smoke-test hook: when RUSTYTEAMS_SMOKE is set, exercise the full
            // CEF bring-up + clean shutdown WITHOUT opening a window (keeps the
            // smoke test headless-friendly). See tests/smoke.rs.
            //
            // on_context_initialized fires synchronously *inside* initialize(),
            // before main() reaches run_message_loop(). Calling quit_message_loop()
            // directly here is a no-op — there is no running loop to quit, so the
            // app would then block in run_message_loop() forever. Instead post the
            // quit onto the UI-thread task queue: it runs the instant the loop
            // starts pumping, mirroring how life_span.rs quits from inside it.
            if std::env::var_os("RUSTYTEAMS_SMOKE").is_some() {
                post_task(ThreadId::UI, Some(&mut SmokeQuitTask::new()));
                return;
            }
            browser::create_main_window();
        }
```

And add this `Task` impl just after the `wrap_browser_process_handler! { … }`
block (`post_task`, `ThreadId`, `quit_message_loop`, and the `wrap_task!` macro
are all in scope via `use cef::*;`):

```rust
wrap_task! {
    struct SmokeQuitTask;

    impl Task {
        fn execute(&self) {
            quit_message_loop();
        }
    }
}
```

- [ ] **Step 2: Verify it builds and behaves**

Run: `make build`
Expected: builds cleanly.

Then manually confirm the hook exits (does not open a window):
- Linux: `RUSTYTEAMS_SMOKE=1 ./target/debug/rustyteams; echo "exit=$?"`
- Windows (Git Bash): `RUSTYTEAMS_SMOKE=1 ./target/debug/rustyteams.exe; echo "exit=$?"`

Expected: process exits on its own within a couple of seconds, no window appears, `exit=0`.

- [ ] **Step 3: Commit**

```bash
git add src/app.rs
git commit -m "feat: RUSTYTEAMS_SMOKE hook for headless startup/shutdown smoke test"
```

---

## Task 6: Headless smoke test (tests/smoke.rs)

**Files:**
- Create: `tests/smoke.rs`

- [ ] **Step 1: Write the test**

Create `tests/smoke.rs`:

```rust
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
                assert!(status.success(), "rustyteams exited with failure: {status:?}");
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
```

- [ ] **Step 2: Confirm it compiles and is ignored by default**

Run: `make test`
Expected: `smoke::binary_starts_and_exits_cleanly` shows as `ignored`; the rest of the suite is unaffected.

- [ ] **Step 3: Run it explicitly and confirm it passes**

Run: `make build && CEF_PATH="$HOME/.local/share/cef" cargo test --test smoke -- --ignored`
Expected: PASS. (On Linux without a display this will fail to launch CEF — run under `xvfb-run --auto-servernum` there, exactly as the CI job does.)

- [ ] **Step 4: Commit**

```bash
git add tests/smoke.rs
git commit -m "test: headless smoke test driving the real binary via RUSTYTEAMS_SMOKE"
```

---

## Task 7: Workspace conversion + xtask crate with `size`

**Files:**
- Modify: `Cargo.toml` (add `[workspace]` as the first table)
- Create: `.cargo/config.toml`
- Create: `xtask/Cargo.toml`
- Create: `xtask/src/main.rs`
- Create: `xtask/src/size.rs`
- Create: `perf/size-budget.tsv`

- [ ] **Step 1: Add the `[workspace]` table to `Cargo.toml`**

Insert at the very top of `Cargo.toml`, *before* the existing `[package]` line:

```toml
[workspace]
members = [".", "xtask"]
default-members = ["."]
resolver = "2"

```

(`default-members = ["."]` means bare `cargo build`/`cargo test` — including `make build`/`make test` — only touch the app, never building `xtask`. The `xtask` crate is built on demand via the alias in the next step.)

- [ ] **Step 2: Create the `.cargo/config.toml` alias**

Create `.cargo/config.toml`:

```toml
[alias]
xtask = "run -p xtask --"
```

- [ ] **Step 3: Create `xtask/Cargo.toml`**

```toml
[package]
name = "xtask"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
sysinfo = "0.39"
```

- [ ] **Step 4: Create `xtask/src/main.rs`**

```rust
use std::process::ExitCode;

mod size;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("size") => size::run(),
        other => {
            eprintln!("usage: cargo xtask <size|startup|mem>");
            if let Some(o) = other {
                eprintln!("unknown subcommand: {o}");
            }
            ExitCode::FAILURE
        }
    }
}
```

- [ ] **Step 5: Create `xtask/src/size.rs`**

```rust
//! Artifact size gate. Reads perf/size-budget.tsv (tab-separated:
//! `<platform>\t<path>\t<max_bytes>`, platform is `windows`/`linux`/`any`,
//! `#` comments and blank lines ignored). Paths are relative to the repo root.
//! A path may be a file or a directory (directory = recursive total). Exits
//! non-zero if any present artifact exceeds its budget.

use std::path::Path;
use std::process::ExitCode;

const BUDGET_FILE: &str = "perf/size-budget.tsv";

pub fn run() -> ExitCode {
    let platform = if cfg!(windows) { "windows" } else { "linux" };

    let contents = match std::fs::read_to_string(BUDGET_FILE) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cannot read {BUDGET_FILE}: {e}");
            return ExitCode::FAILURE;
        }
    };

    let mut breaches = 0u32;
    let mut checked = 0u32;

    for (idx, line) in contents.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').map(str::trim).filter(|s| !s.is_empty()).collect();
        if fields.len() != 3 {
            eprintln!("{BUDGET_FILE}:{}: expected 3 tab-separated fields, got {}", idx + 1, fields.len());
            return ExitCode::FAILURE;
        }
        let (plat, path, max) = (fields[0], fields[1], fields[2]);
        if plat != platform && plat != "any" {
            continue;
        }
        let max_bytes: u64 = match max.parse() {
            Ok(n) => n,
            Err(_) => {
                eprintln!("{BUDGET_FILE}:{}: invalid byte count {max:?}", idx + 1);
                return ExitCode::FAILURE;
            }
        };

        let size = match measure(Path::new(path)) {
            Some(s) => s,
            None => {
                println!("skip  {path} (not found)");
                continue;
            }
        };
        checked += 1;
        let pct = (size as f64 / max_bytes as f64) * 100.0;
        if size > max_bytes {
            println!("FAIL  {path}: {size} > {max_bytes} bytes ({pct:.0}% of budget)");
            breaches += 1;
        } else {
            println!("ok    {path}: {size} <= {max_bytes} bytes ({pct:.0}% of budget)");
        }
    }

    println!("\n{checked} artifact(s) checked, {breaches} over budget.");
    if breaches > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn measure(p: &Path) -> Option<u64> {
    let meta = std::fs::metadata(p).ok()?;
    if meta.is_file() {
        Some(meta.len())
    } else if meta.is_dir() {
        Some(dir_size(p))
    } else {
        None
    }
}

fn dir_size(p: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(p) {
        for entry in entries.flatten() {
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => total += dir_size(&entry.path()),
                Ok(meta) => total += meta.len(),
                Err(_) => {}
            }
        }
    }
    total
}
```

- [ ] **Step 6: Create `perf/size-budget.tsv` (with calibration)**

First create the file with the artifact rows and *temporary* budgets of `999999999999`:

```
# Artifact size budget. Fields: <platform>\t<path>\t<max_bytes>
# platform is windows | linux | any. '#' and blank lines ignored.
# Calibrate max_bytes from a real build (see Step 7), then commit.
windows	target/release/rustyteams.exe	999999999999
windows	target/release	999999999999
linux	target/release/rustyteams	999999999999
linux	target/release	999999999999
```

> Note: separators between fields MUST be real tab characters, not spaces.

- [ ] **Step 7: Build and calibrate the budgets**

Run a release build so the artifacts exist, then measure them:

```bash
make release
cargo xtask size
```

Expected: `cargo xtask size` builds `xtask`, prints the measured size of `target/release/rustyteams[.exe]` and the whole `target/release` dir, and reports `0 over budget` (because the temp budgets are huge).

Now set each `max_bytes` to the printed size × 1.15 (≈15% headroom), rounded up, and replace the `999999999999` placeholders in `perf/size-budget.tsv`. Set only the rows for your current platform; leave the other platform's rows for that platform's CI run to calibrate in a follow-up (or set generous values you are confident exceed them).

Re-run to confirm it still passes:

```bash
cargo xtask size
```

Expected: every present row prints `ok` and the command exits 0.

- [ ] **Step 8: Confirm the app still builds normally under the workspace**

Run: `make test`
Expected: the full unit-test suite still runs and passes; `xtask` is NOT built by this command (default-members excludes it).

- [ ] **Step 9: Commit**

```bash
git add Cargo.toml .cargo/config.toml xtask/ perf/size-budget.tsv
git commit -m "feat(xtask): workspace + artifact size gate (cargo xtask size)"
```

---

## Task 8: `cargo xtask startup`

**Files:**
- Create: `xtask/src/startup.rs`
- Modify: `xtask/src/main.rs` (wire in the subcommand)
- Create: `perf/baselines.toml`

- [ ] **Step 1: Create `xtask/src/startup.rs`**

```rust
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
```

- [ ] **Step 2: Wire it into `xtask/src/main.rs`**

Change `xtask/src/main.rs` to:

```rust
use std::process::ExitCode;

mod size;
mod startup;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("size") => size::run(),
        Some("startup") => startup::run(),
        other => {
            eprintln!("usage: cargo xtask <size|startup|mem>");
            if let Some(o) = other {
                eprintln!("unknown subcommand: {o}");
            }
            ExitCode::FAILURE
        }
    }
}
```

- [ ] **Step 3: Create `perf/baselines.toml`**

```toml
# Performance baselines (informational). `cargo xtask startup` / `cargo xtask mem`
# print measured numbers; compare them here by eye. Update deliberately in a
# reviewed commit when a real change moves the numbers.
#
# Measured on: <record machine + OS here when you first calibrate>

[windows]
startup_ms_median = 0  # fill from `cargo xtask startup`
memory_mib_steady = 0  # fill from `cargo xtask mem`

[linux]
startup_ms_median = 0
memory_mib_steady = 0
```

- [ ] **Step 4: Run and calibrate the startup baseline**

Run: `make release && cargo xtask startup`
Expected: prints 7 per-run timings and a `min/median/max` summary, exits 0.

Record the median into `perf/baselines.toml` under your platform's `startup_ms_median`, and note the machine/OS on the `Measured on:` line.

- [ ] **Step 5: Commit**

```bash
git add xtask/src/startup.rs xtask/src/main.rs perf/baselines.toml
git commit -m "feat(xtask): startup-time measurement (cargo xtask startup)"
```

---

## Task 9: `cargo xtask mem`

**Files:**
- Create: `xtask/src/mem.rs`
- Modify: `xtask/src/main.rs` (wire in the subcommand)

- [ ] **Step 1: Create `xtask/src/mem.rs`**

```rust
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
```

- [ ] **Step 2: Wire it into `xtask/src/main.rs`**

Change `xtask/src/main.rs` to:

```rust
use std::process::ExitCode;

mod mem;
mod size;
mod startup;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("size") => size::run(),
        Some("startup") => startup::run(),
        Some("mem") => mem::run(),
        other => {
            eprintln!("usage: cargo xtask <size|startup|mem>");
            if let Some(o) = other {
                eprintln!("unknown subcommand: {o}");
            }
            ExitCode::FAILURE
        }
    }
}
```

- [ ] **Step 3: Build and verify (confirms the sysinfo 0.39 API matches)**

Run: `cargo xtask mem`
Expected: compiles; launches the app, waits ~8s, prints a `memory: NN.N MiB across K process(es)` line, exits 0.

> If `cargo build -p xtask` fails on `refresh_processes` arity or `name()`/`memory()` return types, the pinned `sysinfo` resolved to a different minor — check the sysinfo migration guide and adjust the two call sites (`refresh_processes(ProcessesToUpdate::All, true)` and `process.name().to_string_lossy()` / `process.memory()`) to that version. The pin is `sysinfo = "0.39"`.

- [ ] **Step 4: Calibrate the memory baseline**

Record the printed MiB into `perf/baselines.toml` under your platform's `memory_mib_steady`.

- [ ] **Step 5: Commit**

```bash
git add xtask/src/mem.rs xtask/src/main.rs perf/baselines.toml
git commit -m "feat(xtask): steady-state memory measurement (cargo xtask mem)"
```

---

## Task 10: CI — smoke job + size gate

**Files:**
- Modify: `.github/workflows/ci.yml` (add two jobs under `jobs:`)

- [ ] **Step 1: Add the `smoke` job**

Append to `.github/workflows/ci.yml`, under `jobs:` (after the existing `lint-and-test` job, same indentation level):

```yaml
  smoke:
    name: smoke (${{ matrix.platform }})
    # Non-blocking initially: display-dependent and may be flaky. Promote to a
    # required check once it has proven stable.
    continue-on-error: true
    strategy:
      fail-fast: false
      matrix:
        include:
          - platform: linux
            os: ubuntu-latest
          - platform: windows
            os: windows-latest
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4

      - uses: dtolnay/rust-toolchain@stable

      - name: Install Linux system deps
        if: matrix.platform == 'linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y --no-install-recommends \
            pkg-config cmake ninja-build build-essential \
            libgtk-3-dev libayatana-appindicator3-dev libglib2.0-dev libxdo-dev \
            libnss3 libatk1.0-0 libatk-bridge2.0-0 libdrm2 libxkbcommon0 \
            libxcomposite1 libxdamage1 libxfixes3 libxrandr2 libgbm1 \
            libasound2t64 libcups2 libxshmfence1 libpango-1.0-0 xvfb

      - uses: Swatinem/rust-cache@v2
        with:
          shared-key: ${{ matrix.platform }}

      - name: Cache CEF binaries (Linux)
        if: matrix.platform == 'linux'
        uses: actions/cache@v4
        with:
          path: ~/.local/share/cef
          key: cef-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}

      - name: Cache CEF binaries (Windows)
        if: matrix.platform == 'windows'
        uses: actions/cache@v4
        with:
          path: ~\.local\share\cef
          key: cef-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}

      - name: Fetch CEF if not cached
        shell: bash
        run: make setup

      # `make build` syncs the CEF runtime into target/debug/ next to the
      # binary the smoke test will spawn.
      - name: Build (syncs CEF runtime to target/debug)
        shell: bash
        run: make build

      - name: Smoke test (Linux, xvfb)
        if: matrix.platform == 'linux'
        shell: bash
        run: |
          CEF_PATH="$HOME/.local/share/cef" \
            xvfb-run --auto-servernum cargo test --test smoke -- --ignored

      - name: Smoke test (Windows)
        if: matrix.platform == 'windows'
        shell: bash
        run: CEF_PATH="$HOME/.local/share/cef" cargo test --test smoke -- --ignored
```

- [ ] **Step 2: Add the `size` job**

Append to `.github/workflows/ci.yml`, under `jobs:` (after the `smoke` job):

```yaml
  size:
    name: artifact size gate (${{ matrix.platform }})
    strategy:
      fail-fast: false
      matrix:
        include:
          - platform: linux
            os: ubuntu-latest
          - platform: windows
            os: windows-latest
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4

      - uses: dtolnay/rust-toolchain@stable

      - name: Install Linux system deps
        if: matrix.platform == 'linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y --no-install-recommends \
            pkg-config cmake ninja-build build-essential \
            libgtk-3-dev libayatana-appindicator3-dev libglib2.0-dev libxdo-dev

      - uses: Swatinem/rust-cache@v2
        with:
          shared-key: ${{ matrix.platform }}

      - name: Cache CEF binaries (Linux)
        if: matrix.platform == 'linux'
        uses: actions/cache@v4
        with:
          path: ~/.local/share/cef
          key: cef-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}

      - name: Cache CEF binaries (Windows)
        if: matrix.platform == 'windows'
        uses: actions/cache@v4
        with:
          path: ~\.local\share\cef
          key: cef-${{ runner.os }}-${{ hashFiles('Cargo.lock') }}

      - name: Fetch CEF if not cached
        shell: bash
        run: make setup

      - name: Release build (syncs CEF runtime)
        shell: bash
        run: make release

      - name: Artifact size gate
        shell: bash
        run: cargo xtask size
```

- [ ] **Step 3: Validate the YAML locally**

Run: `python -c "import yaml,sys; yaml.safe_load(open('.github/workflows/ci.yml')); print('ok')"`
Expected: prints `ok` (no YAML syntax errors).

- [ ] **Step 4: Commit and push the branch to let CI run**

```bash
git add .github/workflows/ci.yml
git commit -m "ci: add headless smoke job (non-blocking) and artifact size gate"
git push -u origin testing-harness
```

- [ ] **Step 5: Confirm CI is green**

Watch the run: `gh run watch` (or check the PR checks).
Expected: `lint-and-test` now runs the new unit tests and passes; `size` passes on both platforms; `smoke` runs (non-blocking) and ideally passes. If the cross-platform size rows were left generous, calibrate the other platform's rows in a follow-up commit once you see its real numbers in the `size` job log.

---

## Self-review notes

- **Spec coverage:** §1.1 unit tests → Tasks 1–4; §1.2 finding-#2 contract → Task 2; §1.3 divergence note → Task 4; §1.4 smoke hook + test → Tasks 5–6; §2.1 workspace/xtask → Task 7; §2.2 startup → Task 8; §2.3 mem → Task 9; §2.4 size → Task 7; §2.5 baselines/budgets → Tasks 7–9; §3.1 unit tests in CI → automatic (Task 1 onward, run by existing `lint-and-test`); §3.2 smoke job + §3.3 size gate → Task 10. The spec's `release.yml` package-artifact size hook (.deb/installer/zip) is intentionally deferred — the core size gate (exe + runtime dir) lands here; extend `size-budget.tsv` + add `cargo xtask size` to `release.yml` as a follow-up once packaging budgets are calibrated.
- **Type/name consistency:** `host_is_allowed`, `url_host`, `url_is_allowed`, `host_from_origin`, `is_url_allowed` match the source. `cargo xtask <size|startup|mem>` subcommands match `size::run`/`startup::run`/`mem::run`, each returning `ExitCode`. `RUSTYTEAMS_SMOKE` and `CARGO_BIN_EXE_rustyteams` are spelled consistently across Tasks 5/6/8 and the CI job.
- **Pins:** `sysinfo = "0.39"` with a build-verify fallback note in Task 9 Step 3.
