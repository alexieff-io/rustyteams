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
        let fields: Vec<&str> = line
            .split('\t')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if fields.len() != 3 {
            eprintln!(
                "{BUDGET_FILE}:{}: expected 3 tab-separated fields, got {}",
                idx + 1,
                fields.len()
            );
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
