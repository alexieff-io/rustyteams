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
