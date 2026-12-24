use bitter_core::i18n::tr;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    ShowVersion,
    ShowHelp,
    Run { args: Vec<OsString> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ParseError {}

pub fn parse_args<I, S>(args: I) -> Result<Action, ParseError>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let _program = args.next();
    let mut passthrough = Vec::new();
    let mut saw_help = false;
    let mut saw_version = false;

    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        match text.as_ref() {
            "-h" | "--help" => saw_help = true,
            "-v" | "--version" => saw_version = true,
            "--" => {
                passthrough.push(arg);
                passthrough.extend(args);
                break;
            }
            // Options of bitter-ui that take a value go through with it.
            "-p" | "--profile" | "--inspect-profile" => {
                let Some(value) = args.next() else {
                    return Err(ParseError {
                        message: tr("{option} needs a value").replace("{option}", &text),
                    });
                };
                passthrough.push(arg.clone());
                passthrough.push(value);
            }
            value if value.starts_with("--profile=") || value.starts_with("--inspect-profile=") => {
                passthrough.push(arg.clone());
            }
            value if value.starts_with('-') && value != "-" => {
                return Err(ParseError {
                    message: tr("unknown option: {option}").replace("{option}", value),
                });
            }
            _ => passthrough.push(arg),
        }
    }

    if saw_help {
        return Ok(Action::ShowHelp);
    }
    if saw_version {
        return Ok(Action::ShowVersion);
    }
    Ok(Action::Run { args: passthrough })
}

pub fn help_text(program: &str) -> String {
    tr("Usage: {program} [OPTION] [URL...]\n\n\
Open web addresses in Bitter Browser.\n\n\
Options:\n\
\x20 -h, --help                Show this help and exit\n\
\x20 -v, --version             Show the version and exit\n\
\x20 -p, --profile NAME        Start with this profile instead of the last one\n\
\x20                           used (when no window is open yet)\n\
\x20     --inspect-profile WHAT  Print part of a profile as JSON and exit\n\n\
bitter-cli passes these to bitter-ui, which keeps the profiles.\n\n\
Automation:\n\
\x20 {program} agent COMMAND   Drive the browser from scripts and AI agents:\n\
\x20                           tabs, pages, input, screenshots and an MCP server.\n\
\x20                           See '{program} agent help'.\n")
    .replace("{program}", program)
}

pub fn version_text() -> String {
    format!("Bitter Browser {VERSION}")
}

pub fn browser_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("BITTER_BROWSER_BIN") {
        return PathBuf::from(path);
    }
    if let Ok(current) = std::env::current_exe()
        && let Some(dir) = current.parent()
    {
        let sibling = dir.join("bitter-ui");
        if sibling.exists() {
            return sibling;
        }
    }
    PathBuf::from("bitter-ui")
}

pub fn run<I, S>(args: I) -> i32
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut args = args.into_iter().map(Into::into);
    let program = args
        .next()
        .unwrap_or_else(|| OsString::from("bitter-cli"))
        .to_string_lossy()
        .into_owned();
    let args: Vec<OsString> = args.collect();
    // `agent` as the first word starts the automation command line. An
    // address or a search for that word is still possible after `--`.
    if args.first().is_some_and(|first| first == "agent") {
        let words: Vec<String> = args[1..]
            .iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect();
        // Not the locked input: the MCP server reads it on another thread.
        let mut input = std::io::BufReader::new(std::io::stdin());
        return bitter_agent::cli::run(
            &words,
            &mut bitter_agent::cli::Environment {
                directory: bitter_agent::paths::control_dir_from_environment(),
                browser: browser_binary(),
                start_wait: std::time::Duration::from_secs(30),
                http_limit: None,
                attach_wait: std::time::Duration::from_secs(120),
                input: &mut input,
                output: &mut std::io::stdout(),
                errors: &mut std::io::stderr(),
            },
        );
    }
    let action = match parse_args(std::iter::once(OsString::from(&program)).chain(args)) {
        Ok(action) => action,
        Err(error) => {
            eprintln!("{error}");
            eprintln!(
                "{}",
                tr("Try '{program} --help' for more information.").replace("{program}", &program)
            );
            return 2;
        }
    };

    match action {
        Action::ShowHelp => {
            print!("{}", help_text(&program));
            0
        }
        Action::ShowVersion => {
            println!("{}", version_text());
            0
        }
        Action::Run { args } => {
            let binary = browser_binary();
            match Command::new(&binary).args(&args).status() {
                Ok(status) => status.code().unwrap_or(1),
                Err(error) => {
                    eprintln!(
                        "{}",
                        tr("Could not launch {path}: {error}")
                            .replace("{error}", &error.to_string())
                            .replace("{path}", &binary.to_string_lossy())
                    );
                    1
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn parses_help_and_version() {
        assert_eq!(
            parse_args(["bitter-cli", "--help"]).unwrap(),
            Action::ShowHelp
        );
        assert_eq!(
            parse_args(["bitter-cli", "-v"]).unwrap(),
            Action::ShowVersion
        );
        assert_eq!(
            parse_args(["bitter-cli", "--version", "https://example.test"]).unwrap(),
            Action::ShowVersion
        );
    }

    #[test]
    fn parses_urls_and_passthrough() {
        assert_eq!(
            parse_args(["bitter-cli", "https://example.test", "bitter://history"]).unwrap(),
            Action::Run {
                args: vec![
                    OsString::from("https://example.test"),
                    OsString::from("bitter://history")
                ]
            }
        );
        assert_eq!(
            parse_args(["bitter-cli", "--", "--not-an-option"]).unwrap(),
            Action::Run {
                args: vec![OsString::from("--"), OsString::from("--not-an-option")]
            }
        );
    }

    #[test]
    fn rejects_unknown_options() {
        let error = parse_args(["bitter-cli", "--nope"]).unwrap_err();
        assert!(error.to_string().contains("unknown option: --nope"));
    }

    #[test]
    fn help_and_version_text_are_stable() {
        let help = help_text("bitter-cli");
        assert!(help.contains("Usage: bitter-cli [OPTION] [URL...]"));
        assert!(help.contains("--help"));
        assert!(help.contains("--version"));
        assert!(help.contains("--profile NAME"));
        assert!(help.contains("--inspect-profile WHAT"));
        // A line that continues a Rust literal loses its leading spaces.
        for option in [
            "  -h, --help  ",
            "  -v, --version  ",
            "  -p, --profile NAME  ",
        ] {
            assert!(
                help.lines().any(|line| line.starts_with(option)),
                "{option:?} is not in its column:\n{help}"
            );
        }
        assert_eq!(version_text(), format!("Bitter Browser {VERSION}"));
    }

    #[test]
    fn browser_binary_honors_override() {
        let _guard = ENV_LOCK.lock().unwrap();
        let real_old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/tmp/sentinel-bitter-ui");
        }
        let old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/tmp/fake-bitter-ui");
        }
        assert_eq!(browser_binary(), PathBuf::from("/tmp/fake-bitter-ui"));
        unsafe {
            match old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
            match real_old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
        }
    }

    #[test]
    fn run_reports_launch_errors() {
        let _guard = ENV_LOCK.lock().unwrap();
        let real_old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/tmp/sentinel-bitter-ui");
        }
        let old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/definitely/missing/bitter-ui");
        }
        assert_eq!(run(["bitter-cli", "https://example.test"]), 1);
        unsafe {
            match old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
            match real_old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
        }
    }

    #[test]
    fn agent_as_the_first_word_starts_the_automation_command_line() {
        assert_eq!(run(["bitter-cli", "agent", "help"]), 0);
        assert_eq!(run(["bitter-cli", "agent"]), 2);
        assert_eq!(run(["bitter-cli", "agent", "fly"]), 2);
        assert!(help_text("bitter-cli").contains("bitter-cli agent COMMAND"));
        // Anywhere else, the word is an address or a search, as before.
        assert_eq!(
            parse_args(["bitter-cli", "--", "agent"]),
            Ok(Action::Run {
                args: vec![OsString::from("--"), OsString::from("agent")]
            })
        );
    }

    #[test]
    fn run_handles_help_version_and_bad_args() {
        assert_eq!(run(["bitter-cli", "--help"]), 0);
        assert_eq!(run(["bitter-cli", "--version"]), 0);
        assert_eq!(run(["bitter-cli", "--bogus"]), 2);
    }

    #[test]
    fn browser_binary_falls_back_without_override() {
        let _guard = ENV_LOCK.lock().unwrap();
        let real_old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/tmp/sentinel-bitter-ui");
        }
        let old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::remove_var("BITTER_BROWSER_BIN");
        }
        let binary = browser_binary();
        // With no override and no sibling next to the test binary, fall back to the name.
        assert!(
            binary.as_path() == std::path::Path::new("bitter-ui") || binary.ends_with("bitter-ui"),
            "{binary:?}"
        );
        unsafe {
            match old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
            match real_old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
        }
    }

    #[test]
    fn run_launches_configured_binary_and_defaults_program_name() {
        let _guard = ENV_LOCK.lock().unwrap();
        let real_old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/tmp/sentinel-bitter-ui");
        }
        let old = std::env::var_os("BITTER_BROWSER_BIN");
        unsafe {
            std::env::set_var("BITTER_BROWSER_BIN", "/bin/true");
        }
        // Empty args exercises the default program name; /bin/true exercises success path.
        assert_eq!(run(std::iter::empty::<&str>()), 0);
        assert_eq!(run(["bitter-cli"]), 0);
        unsafe {
            match old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
            match real_old {
                Some(value) => std::env::set_var("BITTER_BROWSER_BIN", value),
                None => std::env::remove_var("BITTER_BROWSER_BIN"),
            }
        }
    }

    #[test]
    fn profile_options_pass_through_with_their_values() {
        let run = |args: &[&str]| parse_args(args.iter().copied());
        assert_eq!(
            run(&["bitter-cli", "--profile", "Work", "https://example.test/"]).unwrap(),
            Action::Run {
                args: vec![
                    "--profile".into(),
                    "Work".into(),
                    "https://example.test/".into()
                ]
            }
        );
        assert_eq!(
            run(&["bitter-cli", "-p", "Work"]).unwrap(),
            Action::Run {
                args: vec!["-p".into(), "Work".into()]
            }
        );
        assert_eq!(
            run(&["bitter-cli", "--profile=Work", "--inspect-profile=session"]).unwrap(),
            Action::Run {
                args: vec!["--profile=Work".into(), "--inspect-profile=session".into()]
            }
        );
        // A value that looks like an option is still the value.
        assert_eq!(
            run(&["bitter-cli", "--inspect-profile", "--help"]).unwrap(),
            Action::Run {
                args: vec!["--inspect-profile".into(), "--help".into()]
            }
        );
        for option in ["--profile", "-p", "--inspect-profile"] {
            let error = run(&["bitter-cli", option]).unwrap_err();
            assert_eq!(error.to_string(), format!("{option} needs a value"));
        }
        assert!(run(&["bitter-cli", "--profiles"]).is_err());
    }
}
