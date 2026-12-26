mod runtime;
mod terminal;

use std::process::ExitCode;

fn main() -> ExitCode {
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
                eprintln!("probe failed: {error}");
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("unknown argument: {other}");
            print_help();
            ExitCode::FAILURE
        }
        None => match terminal::run() {
            Ok(()) => ExitCode::SUCCESS,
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
         USBGuard D-Bus terminal interface (read-only TUI).\n\n\
         Usage:\n\
           usbguard-tui-rs           run the read-only TUI\n\
           usbguard-tui-rs --probe   run one headless read-only D-Bus probe\n\
           usbguard-tui-rs --version\n\
           usbguard-tui-rs --help\n\n\
         Requires the org.usbguard1 D-Bus service and read-only access.\n\
         Guarded mutation backend and engine are not wired to TUI controls in\n\
         this build; no action key authorizes, blocks, appends or removes policy.",
        env!("CARGO_PKG_VERSION")
    );
}
