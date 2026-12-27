mod runtime;
mod terminal;

use std::process::ExitCode;

use rusbguard_tui::security;
use rusbguard_tui::ui::ColorPolicy;
use rusbguard_tui::ui::text::sanitize;

fn main() -> ExitCode {
    if let Err(error) = security::ensure_non_root() {
        eprintln!("rusbguard-tui: {error}");
        return ExitCode::FAILURE;
    }
    let raw_arguments: Vec<String> = std::env::args().skip(1).collect();
    let (color_policy, arguments) = match parse_color_arguments(&raw_arguments) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("rusbguard-tui: {error}");
            print_help();
            return ExitCode::FAILURE;
        }
    };
    match arguments.first().map(String::as_str) {
        Some("--version") => {
            println!("rusbguard-tui {}", env!("CARGO_PKG_VERSION"));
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
        None => match terminal::run(color_policy) {
            Ok(terminal::RunOutcome::Completed) => ExitCode::SUCCESS,
            Ok(terminal::RunOutcome::Signal(signal)) => ExitCode::from(signal.exit_code()),
            Err(error) => {
                eprintln!("rusbguard-tui: {error}");
                ExitCode::FAILURE
            }
        },
    }
}

fn print_help() {
    println!(
        "rusbguard-tui {}\n\n\
         USBGuard D-Bus terminal interface with guarded temporary mutations.\n\n\
         Usage:\n\
           rusbguard-tui           run the TUI\n\
           rusbguard-tui --probe   run one headless read-only D-Bus probe\n\
           rusbguard-tui --version\n\
           rusbguard-tui --help\n\n\
         Color:\n\
           --color <auto|never|always|16|256|truecolor>\n\
           Also honors NO_COLOR and RUSBGUARD_TUI_COLOR.\n\n\
         Run as a non-root user. Refuses effective UID 0. Requires the\n\
         org.usbguard1 D-Bus service and Polkit authorization for mutations.\n\
         Temporary allow/block requires explicit confirmation. Permanent\n\
         device actions and existing-rule removal are disabled.",
        env!("CARGO_PKG_VERSION")
    );
}

fn parse_color_arguments(args: &[String]) -> Result<(ColorPolicy, Vec<String>), String> {
    let mut policy = ColorPolicy::from_env()?;
    let mut remaining = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        if argument == "--color" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "--color requires a mode value".to_owned())?;
            policy = ColorPolicy::parse(value)?;
        } else if let Some(value) = argument.strip_prefix("--color=") {
            policy = ColorPolicy::parse(value)?;
        } else {
            remaining.push(argument.clone());
        }
        index += 1;
    }
    Ok((policy, remaining))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_arguments_are_parsed_without_consuming_commands() {
        let args = vec!["--color=never".to_owned(), "--probe".to_owned()];
        let (policy, remaining) = parse_color_arguments(&args).expect("valid color arguments");
        assert_eq!(policy, ColorPolicy::Never);
        assert_eq!(remaining, vec!["--probe".to_owned()]);
        let (policy, remaining) = parse_color_arguments(&["--color".to_owned(), "256".to_owned()])
            .expect("separate color value");
        assert_eq!(policy, ColorPolicy::Ansi256);
        assert!(remaining.is_empty());
        assert!(parse_color_arguments(&["--color=invalid".to_owned()]).is_err());
        assert!(parse_color_arguments(&["--color".to_owned()]).is_err());
    }
}
