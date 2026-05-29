# RustyTeams — Functional & Performance Testing Design

**Date:** 2026-05-29
**Status:** Approved (design); pending implementation plan
**Scope:** Introduce the project's first automated tests (functional) and a performance-measurement harness, *before* fixing any of the findings in `ENGINEERING_AUDIT.md`. This work closes finding #5 (zero tests) and pre-stages findings #2 and #7.

---

## Goals

1. **Functional testing** — unit-test the security-critical pure logic (allowlist matching + all URL/host parsers), plus one headless smoke test that the real binary starts and shuts down cleanly.
2. **Performance testing** — measure startup time, memory footprint, and shipped-artifact size. Startup/memory are on-demand local tooling against documented baselines; artifact size is a deterministic CI gate.

## Non-goals

- No full end-to-end / DevTools-driven browser automation.
- No parser micro-benchmarks (the parsers are not hot paths).
- No fixing of audit findings in this change. The tests *encode the target* for #2 and *document the divergence* for #7, but the code stays as-is.
- Findings #14 (`cargo audit`) and #15 (release-gates-on-CI) are out of scope.

---

## Approach (decided)

**Approach A — test in place, codify intended behavior.** Tests are added as in-module `#[cfg(test)] mod tests` blocks, so they reach private functions with no refactor and no `pub` changes. Correct cases assert and pass today. The known-vulnerable inputs from finding #2 are written asserting the *desired secure verdict* and marked `#[ignore]`, keeping CI green while encoding the security contract. Fixing #2 later becomes "delete the `#[ignore]`s and make them pass."

Rejected alternatives:
- **Consolidate-then-test (B):** refactors security logic (#7) before a safety net exists; contradicts "tests first."
- **Characterization tests (C):** would assert the current *buggy* behavior; reads badly and fights the eventual fix.

---

## Part 1 — Functional testing

### 1.1 Unit tests (in-module, pure logic)

Add `#[cfg(test)] mod tests` to each file below. No production-code changes for these.

| File | Functions under test | Representative cases |
|------|---------------------|----------------------|
| `src/browser.rs` | `host_is_allowed` | apex match (`microsoft.com`); subdomain (`foo.sharepoint.com`); **`evilmicrosoft.com` rejected**; `notmicrosoft.com` rejected; trailing-dot (`teams.microsoft.com.`); uppercase normalized; empty string → false; `evil.com.microsoft.com` (legit subdomain → allowed); `microsoft.com.evil.com` (→ rejected) |
| `src/handlers/request.rs` | `url_host`, `url_is_allowed` | host extraction; port stripping (`:443`); allowed vs external verdict; **+ finding #2 bypass rows (ignored)** |
| `src/handlers/permission.rs` | `host_from_origin` | host extraction; lowercasing (`HTTPS://TEAMS...`); port stripping; allowed/blocked origin |
| `src/handlers/life_span.rs` | `url_host`, `is_url_allowed` | normal verdicts; **+ divergence-from-`request.rs` case** (this copy has no scheme guard — finding #7) |

### 1.2 Finding #2 security contract (the `#[ignore]`d rows)

Written in `request.rs` tests, asserting the **desired secure verdict** (blocked / not-loaded-in-app), each marked:

```rust
#[ignore = "security target — un-ignore when finding #2 is fixed"]
```

Rows:

| Input | Desired verdict |
|-------|-----------------|
| `http://evil.com\@teams.microsoft.com/` | not in-app (host is `evil.com`) |
| `HTTPS://evil.com/` | not in-app (uppercase scheme still an https nav to evil.com) |
| `  https://evil.com/` | not in-app (leading whitespace trimmed) |
| `file:///etc/passwd` | blocked |
| `data:text/html,<phish>` | not loaded in trusted window |

Rationale: CI stays green now; the suite documents the exact target; the #2 fix is verified by deleting the `#[ignore]`s.

### 1.3 Duplication note (finding #7)

The parser logic exists in 4 copies. Tests are added per-copy for now; they **document the divergence** between copies (e.g. `request.rs` blanket-allows non-http schemes while `life_span.rs` routes them external). When finding #7 consolidates into one `classify_url`, these test blocks collapse into one module.

### 1.4 Smoke test (one integration test, real binary)

**Production hook** — `src/app.rs`, in `BrowserProcessHandler::on_context_initialized`:

```text
if std::env::var_os("RUSTYTEAMS_SMOKE").is_some() {
    quit_message_loop();   // skip create_main_window(); exercise bring-up + clean shutdown
    return;
}
browser::create_main_window();
```

This drives the full CEF init → shutdown path **without opening a window**, keeping it headless-friendly. Subprocesses (`--type=...`) return before this path, so the env var is harmless to them.

**`tests/smoke.rs`** — integration test:
- Resolves the binary via `env!("CARGO_BIN_EXE_rustyteams")`.
- Spawns it with `RUSTYTEAMS_SMOKE=1`.
- A watchdog thread kills the process and fails the test if it does not exit within a timeout (e.g. 30s).
- Asserts the process exits successfully.
- Marked `#[ignore]` so default `cargo test` (and the main CI job) skip it.

**Runtime-colocation wrinkle:** the spawned binary needs `libcef` / `*.pak` / snapshots beside the *test* binary's profile dir. The smoke CI job syncs the CEF runtime into the correct profile dir before running (extends the existing `make` runtime-sync logic).

---

## Part 2 — Performance tooling

### 2.1 `cargo xtask` workspace crate

Convert the repo to a 2-member workspace so the perf logic is cross-platform Rust (no PowerShell/bash duplication; relevant because dev is on Windows and Linux is in scope).

```
Cargo.toml            # add [workspace] members = [".", "xtask"]
.cargo/config.toml    # alias: xtask = "run -p xtask --"
xtask/
  Cargo.toml          # deps: sysinfo (process RSS); minimal
  src/main.rs         # subcommands: startup | mem | size
perf/
  baselines.toml      # documented expected startup/memory ranges per platform
  size-budget.toml    # hard size thresholds per artifact (used by CI gate)
```

**Invariant:** `sysinfo` and all perf deps live in `xtask` only — the shipped app's dependency tree is untouched. (Keeps the "lean, no Electron" footprint intact and avoids enlarging finding #14's audit surface.)

### 2.2 `cargo xtask startup`

- Reuses the `RUSTYTEAMS_SMOKE` hook: launches the built binary, measures wall-clock from spawn → clean exit.
- Runs N iterations (e.g. 5–10); reports **min / median / max**.
- Metric definition (documented honestly): "time to initialize CEF and reach context-initialized." **Excludes** Teams page first-paint.
- Prints measured vs. `perf/baselines.toml`. **Never fails** — informational.

### 2.3 `cargo xtask mem`

- Launches the app *normally* (real window); waits for steady state (~few seconds).
- Sums **RSS across the whole process tree** (browser + renderer + GPU all share the `rustyteams` exe name) via `sysinfo`.
- Reports peak/steady RSS; prints measured vs. baseline. **Never fails.**
- Requires a display → **local-only, never CI.**

### 2.4 `cargo xtask size`

- Measures shipped-artifact sizes and compares to `perf/size-budget.toml`.
- **Exits non-zero on breach** (the one deterministic, gating metric).
- Budget targets: exe, total runtime dir, and (at release time) `.deb` / installer / `.zip`.

### 2.5 Baselines & budgets

- `perf/baselines.toml`: expected startup/memory ranges per platform; updating it is a deliberate, reviewed commit so drift is visible in `git`.
- `perf/size-budget.toml`: max sizes; bumping a budget is a reviewed diff so artifact growth is intentional and visible.

---

## Part 3 — CI wiring (`.github/workflows/`)

### 3.1 Unit tests — no new CI

They are plain `cargo test`, so they run automatically inside the existing `lint-and-test` matrix (Linux + Windows, CEF runtime already cached/present). The `#[ignore]`d bypass + smoke tests stay out of this job, keeping it fast.

### 3.2 Smoke job (new, non-blocking initially)

- Reuses the CEF cache + `make setup` + runtime sync already in `ci.yml`.
- Syncs the CEF runtime beside the test binary's profile dir (see §1.4 wrinkle).
- Runs `cargo test -- --ignored`. Linux wraps in `xvfb-run`; Windows runs directly.
- Lands **non-blocking** (display-dependent, potentially flaky); promote to required once stable.

### 3.3 Size gate (new)

- A `size` CI job: `--release` build → sync runtime → `cargo xtask size` checking **exe + runtime-dir** budgets. Deterministic → gates cleanly.
- The same `cargo xtask size` is invoked in `release.yml` after packaging to check **`.deb` / installer / `.zip`** budgets (artifacts that only exist at release time).

---

## Deliverables checklist

- [ ] `#[cfg(test)] mod tests` in `browser.rs`, `request.rs`, `permission.rs`, `life_span.rs`
- [ ] Finding #2 `#[ignore]`d security-contract tests in `request.rs`
- [ ] `RUSTYTEAMS_SMOKE` hook in `app.rs`
- [ ] `tests/smoke.rs` (`#[ignore]`d)
- [ ] Workspace conversion: root `Cargo.toml` `[workspace]`, `.cargo/config.toml` alias
- [ ] `xtask` crate with `startup` / `mem` / `size` subcommands
- [ ] `perf/baselines.toml`, `perf/size-budget.toml`
- [ ] CI: smoke job (non-blocking), size job; `release.yml` size hook

## Relationship to audit findings

- **Closes** #5 (zero tests / false-green CI).
- **Pre-stages** #2 (security contract ready to un-ignore) and #7 (test blocks document divergence, collapse on consolidation).
- **Adjacent, untouched:** #11 (an `rfd` bump brings `AsyncFileDialog`), #14, #15.
