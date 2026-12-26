mod runtime;
mod terminal;

use std::process::ExitCode;

use usbguard_tui_rs::security;
use usbguard_tui_rs::ui::text::sanitize;

fn main() -> ExitCode {
    if let Err(error) = security::ensure_non_root() {
        eprintln!("usbguard-tui-rs: {error}");
        return ExitCode::FAILURE;
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--version") => {
            println!("usbguard-tui-rs {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help") => {
            print_help();
            ExitCode::SUCCESS
        }
        Some("--probe") => match runtime::probe_blocking() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("probe failed: {}", sanitize(&error, 300));
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("unknown argument: {other}");
            print_help();
            ExitCode::FAILURE
        }
        None => match terminal::run() {
            Ok(terminal::RunOutcome::Completed) => ExitCode::SUCCESS,
            Ok(terminal::RunOutcome::Signal(signal)) => ExitCode::from(signal.exit_code()),
            Err(error) => {
                eprintln!("usbguard-tui-rs: {error}");
                ExitCode::FAILURE
            }
        },
    }
}

fn print_help() {
    println!(
        "usbguard-tui-rs {}\n\n\
         USBGuard D-Bus terminal interface with guarded temporary mutations.\n\n\
         Usage:\n\
           usbguard-tui-rs           run the TUI\n\
           usbguard-tui-rs --probe   run one headless read-only D-Bus probe\n\
           usbguard-tui-rs --version\n\
           usbguard-tui-rs --help\n\n\
         Run as a non-root user. Refuses effective UID 0. Requires the\n\
         org.usbguard1 D-Bus service and Polkit authorization for mutations.\n\
         Temporary allow/block requires explicit confirmation. Permanent\n\
         device actions and existing-rule removal are disabled.",
        env!("CARGO_PKG_VERSION")
    );
}
