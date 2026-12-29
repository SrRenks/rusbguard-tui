mod runtime;
mod terminal;

use std::process::ExitCode;

use rusbguard_tui::security;
use rusbguard_tui::tty_agent::AuthAgentMode;
use rusbguard_tui::ui::ColorPolicy;
use rusbguard_tui::ui::text::sanitize;

fn main() -> ExitCode {
    if let Err(error) = security::ensure_non_root() {
        eprintln!("rusbguard-tui: {error}");
        return ExitCode::FAILURE;
    }
    let raw_arguments: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse_arguments(&raw_arguments) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("rusbguard-tui: {error}");
            print_help();
            return ExitCode::FAILURE;
        }
    };
    match options.arguments.first().map(String::as_str) {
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
        None => match terminal::run(options.color_policy, options.auth_agent) {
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
         Polkit agent:\n\
           --auth-agent <external|auto>\n\
           auto (default): use the session agent, or on a local TTY without\n\
           DISPLAY/WAYLAND_DISPLAY start a temporary pkttyagent for one\n\
           confirmed mutation and restore the TUI.\n\
           external: always rely on an existing desktop or external agent.\n\n\
         Run as a non-root user. Refuses effective UID 0. Requires the\n\
         org.usbguard1 D-Bus service and Polkit authorization for mutations.\n\
         Temporary allow/block requires explicit confirmation. Permanent\n\
         device actions are manual only: Shift+A/Shift+B shows a warning\n\
         and exact USBGuard CLI command. Existing-rule removal is limited\n\
         to session-added rules.",
        env!("CARGO_PKG_VERSION")
    );
}

struct ParsedArguments {
    color_policy: ColorPolicy,
    auth_agent: AuthAgentMode,
    arguments: Vec<String>,
}

fn parse_arguments(args: &[String]) -> Result<ParsedArguments, String> {
    let mut color_policy = ColorPolicy::from_env()?;
    let mut auth_agent = AuthAgentMode::default();
    let mut arguments = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        if argument == "--color" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "--color requires a mode value".to_owned())?;
            color_policy = ColorPolicy::parse(value)?;
        } else if let Some(value) = argument.strip_prefix("--color=") {
            color_policy = ColorPolicy::parse(value)?;
        } else if argument == "--auth-agent" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "--auth-agent requires a mode value".to_owned())?;
            auth_agent = AuthAgentMode::parse(value)?;
        } else if let Some(value) = argument.strip_prefix("--auth-agent=") {
            auth_agent = AuthAgentMode::parse(value)?;
        } else {
            arguments.push(argument.clone());
        }
        index += 1;
    }
    Ok(ParsedArguments {
        color_policy,
        auth_agent,
        arguments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_arguments_are_parsed_without_consuming_commands() {
        let args = vec!["--color=never".to_owned(), "--probe".to_owned()];
        let options = parse_arguments(&args).expect("valid color arguments");
        assert_eq!(options.color_policy, ColorPolicy::Never);
        assert_eq!(options.arguments, vec!["--probe".to_owned()]);
        let options = parse_arguments(&["--color".to_owned(), "256".to_owned()])
            .expect("separate color value");
        assert_eq!(options.color_policy, ColorPolicy::Ansi256);
        assert!(options.arguments.is_empty());
        assert!(parse_arguments(&["--color=invalid".to_owned()]).is_err());
        assert!(parse_arguments(&["--color".to_owned()]).is_err());
    }

    #[test]
    fn auth_agent_defaults_to_auto_and_parses_both_modes() {
        let options = parse_arguments(&[]).expect("default arguments");
        assert_eq!(options.auth_agent, AuthAgentMode::Auto);
        let options = parse_arguments(&["--auth-agent=auto".to_owned()]).expect("auto flag");
        assert_eq!(options.auth_agent, AuthAgentMode::Auto);
        let options = parse_arguments(&["--auth-agent".to_owned(), "external".to_owned()])
            .expect("external flag");
        assert_eq!(options.auth_agent, AuthAgentMode::External);
        assert!(parse_arguments(&["--auth-agent=invalid".to_owned()]).is_err());
        assert!(parse_arguments(&["--auth-agent".to_owned()]).is_err());
    }
}
