//! The `agent` command line: one command for every tool, plus the
//! commands that start and stop the browser and serve MCP.

use crate::base64;
use crate::client::{Client, ClientError};
use crate::launch::{Launch, connect_or_start};
use crate::mcp;
use crate::tools::{Group, TOOLS, find, render};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

/// The command worked.
pub const EXIT_OK: i32 = 0;
/// The browser refused or failed the command.
pub const EXIT_FAILED: i32 = 1;
/// The command line is wrong.
pub const EXIT_USAGE: i32 = 2;
/// No browser could be reached or started.
pub const EXIT_UNREACHABLE: i32 = 3;

/// The file a screenshot goes to when no other is named.
pub const DEFAULT_SCREENSHOT: &str = "bitter-screenshot.png";
/// The folder a trace goes to when no other is named.
pub const DEFAULT_TRACE: &str = "bitter-trace";

/// Writes a trace as a folder: one picture for each step, `trace.json`
/// with the steps, and `index.html` to look at them. Returns the number
/// of steps.
fn save_trace(folder: &std::path::Path, trace: &mut Value) -> std::io::Result<usize> {
    std::fs::create_dir_all(folder)?;
    let mut rows = String::new();
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let steps = trace["steps"]
        .as_array_mut()
        .map(std::mem::take)
        .unwrap_or_default();
    let mut kept = Vec::new();
    for (index, mut step) in steps.into_iter().enumerate() {
        let picture = step
            .as_object_mut()
            .and_then(|step| step.remove("image_base64"))
            .and_then(|image| image.as_str().and_then(base64::decode));
        let read = step.clone();
        let text = |name: &str| escape(read.get(name).and_then(Value::as_str).unwrap_or(""));
        let mut image = String::new();
        if let Some(bytes) = picture {
            // By what the picture is, not by a name it was given.
            let extension = if bytes.starts_with(b"\x89PNG") {
                "png"
            } else {
                "jpg"
            };
            let name = format!("step-{:03}.{extension}", index + 1);
            std::fs::write(folder.join(&name), bytes)?;
            image = format!(
                "<img src=\"{name}\" alt=\"The page after step {}\">",
                index + 1
            );
            step["image"] = json!(name);
        }
        rows.push_str(&format!(
            "<section><h2>{}. {} <small>{} ms</small></h2><p>{}</p><p><code>{}</code></p>{image}</section>\n",
            index + 1,
            text("call"),
            step["at_ms"].as_u64().unwrap_or(0),
            text("outcome"),
            text("url"),
        ));
        kept.push(step);
    }
    let count = kept.len();
    trace["steps"] = Value::Array(kept);
    std::fs::write(folder.join("trace.json"), format!("{trace:#}\n"))?;
    std::fs::write(
        folder.join("index.html"),
        format!(
            "<!doctype html><meta charset=\"utf-8\"><title>Bitter Browser trace</title>\
             <style>body{{font:15px system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem}}\
             section{{border-top:1px solid #ccc;padding:1rem 0}}h2{{font-size:1.1rem;margin:0}}\
             small{{color:#666;font-weight:normal}}img{{max-width:100%;border:1px solid #ccc}}</style>\
             <h1>Trace: {count} steps</h1>\n{rows}"
        ),
    )?;
    Ok(count)
}

/// The file a HAR document goes to when no other is named.
pub const DEFAULT_HAR: &str = "bitter-network.har";

/// Seconds since the Unix epoch as an ISO 8601 text in UTC.
fn iso_time(seconds: u64) -> String {
    let days = seconds / 86_400;
    let (hour, minute, second) = (seconds % 86_400 / 3600, seconds % 3600 / 60, seconds % 60);
    // Days to a date, in the proleptic Gregorian calendar (Howard
    // Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// The file a PDF goes to when no other is named.
pub const DEFAULT_PDF: &str = "bitter-page.pdf";
/// Where `video stop` writes the video without `--output`.
pub const DEFAULT_VIDEO: &str = "bitter-video.webm";

/// What the command line works with. Tests give their own.
pub struct Environment<'a> {
    /// The control directory, when the environment names one.
    pub directory: Option<PathBuf>,
    /// The `bitter-ui` binary to start.
    pub browser: PathBuf,
    /// How long a started browser may take to answer.
    pub start_wait: Duration,
    /// How long `attach` waits for the person's answer.
    pub attach_wait: Duration,
    /// How many HTTP connections `mcp --http` serves before it ends;
    /// without a limit, for as long as the process runs. For tests.
    pub http_limit: Option<usize>,
    /// It can be read on another thread: the MCP server does.
    pub input: &'a mut (dyn BufRead + Send),
    pub output: &'a mut dyn Write,
    pub errors: &'a mut dyn Write,
}

/// A command that failed: the exit code and what to tell the person.
struct Failure {
    code: i32,
    kind: &'static str,
    message: String,
}

impl Failure {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_USAGE,
            kind: "usage",
            message: message.into(),
        }
    }
}

impl From<ClientError> for Failure {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::NotRunning(message) => Self {
                code: EXIT_UNREACHABLE,
                kind: "not_running",
                message,
            },
            ClientError::Connection(message) => Self {
                code: EXIT_UNREACHABLE,
                kind: "connection",
                message,
            },
            ClientError::Rpc(error) => Self {
                code: EXIT_FAILED,
                kind: error.kind.name(),
                message: error.message,
            },
            ClientError::Cancelled => Self {
                code: EXIT_FAILED,
                kind: "cancelled",
                message: "The call was cancelled.".to_owned(),
            },
        }
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self {
            code: EXIT_FAILED,
            kind: "io",
            message: error.to_string(),
        }
    }
}

/// The help text.
pub fn help() -> String {
    let mut text = String::from(
        "Usage: bitter-cli agent COMMAND [ARGUMENTS] [--json]\n\n\
         Drive Bitter Browser from scripts and AI agents. The browser runs with a\n\
         separate profile named Agent; your own profile is never used.\n\n\
         Browser:\n  \
         start [--headless] [--hosts LIST] [--uploads DIR] [--allow GRANTS | --yolo]\n               \
         [--profile NAME | --temporary] [--owner PID]\n                         \
         Start the browser with automation on; with --hosts, pages\n                         \
         load only from these hosts and their subdomains, and with\n                         \
         --block-hosts LIST never from those; with\n                         \
         --uploads, files of that folder can be given to pages.\n                         \
         --allow grants more: permissions, files, browser-pages,\n                         \
         uploads, profile; --yolo grants all of them.\n                         \
         --timezone ZONE sets the time zone pages are told;\n                         \
         --scale N draws headless pages at N device pixels (1 to 3);\n                         \
         --temporary uses a profile that is removed at the end;\n                         \
         --owner PID ends the browser when that process ends\n  \
         stop                   Close that browser\n  \
         status                 Say whether it runs, and what it has open\n  \
         sessions               List the sessions that have a browser\n  \
         attach                 Ask the person, in the browser window that is open, to let\n                         \
         this program control it; then use --attached\n  \
         completions bash|zsh|fish\n                         \
         Print the completion script of a shell\n  \
         man | reference        Print the manual page, or the tool reference in Markdown\n  \
         sign-ins HOSTS         Copy your sign-ins of these sites, such as github.com, from\n                         \
         the browser window you have open into the Agent profile,\n                         \
         after you allow it in that window\n  \
         state save FILE | load FILE\n                         \
         Save the cookies and the local storage and IndexedDB databases\n                         \
         of the sites to a file for you only, or load them into this session\n  \
         fetch URL [--dump markdown|text|html|snapshot] [--max-chars N] [--timeout-ms N]\n                         \
         Print one page and leave nothing open\n  \
         mcp [--read-only] [--caps GROUPS] [--headless] [--hosts LIST] [--no-start] [--own]\n      \
         [--exclusive] [--shared] [--prewarm] [--http PORT]\n                         \
         Serve the Model Context Protocol on standard input and output,\n                         \
         or with --http on that port of this machine, with a token;\n                         \
         the browser it starts ends with it unless --keep is given;\n                         \
         with --exclusive, no other client is accepted meanwhile;\n                         \
         the server uses only the tabs it opens, which close when it\n                         \
         ends; with --shared, every tab of the browser; with\n                         \
         --prewarm, the browser starts with the server\n  \
         har [-o FILE]          Save the network list of the tab as a HAR file\n  \
         trace start | stop [-o DIR]\n                         \
         Record every call with a picture of the page after it\n\n\
         Tabs and pages:\n",
    );
    for tool in TOOLS {
        text.push_str(&format!("  {}\n      {}\n", tool.usage(), tool.summary));
    }
    text.push_str(
        "\nOptions:\n  \
         --json                 Print the result as JSON\n  \
         --session NAME         Work with the session of this name: a browser of its own,\n                         \
         with its own profile, beside the others\n  \
         --attached             Work with the window the person let this program control\n  \
         -o, --output FILE      Where `screenshot`, `pdf`, `har`, `body` and `video stop` write\n                         \
         their file\n\n\
         Tool groups for --caps: read, navigate, input, script, network.\n\
         Exit status: 0 done, 1 the browser refused or failed, 2 wrong usage,\n\
         3 no browser could be reached.\n",
    );
    text
}

/// The help of one command, for `bitter-cli agent COMMAND --help`: the
/// usage and the arguments of a tool, or the lines of the general help
/// that describe a browser command.
pub fn command_help(command: &str) -> Option<String> {
    if let Some(tool) = find(command) {
        let mut text = format!(
            "Usage: bitter-cli agent {} [--json] [--session NAME | --attached]\n\n{}\n",
            tool.usage(),
            tool.summary
        );
        let params: Vec<_> = tool
            .params
            .iter()
            .filter(|param| !param.command_line_only())
            .collect();
        if !params.is_empty() {
            text.push_str("\nArguments:\n");
        }
        for param in params {
            let name = if param.positional {
                param.name.to_uppercase()
            } else {
                param.option()
            };
            text.push_str(&format!("  {name}\n      {}", param.help));
            if !param.choices.is_empty() {
                text.push_str(&format!(" One of: {}.", param.choices.join(", ")));
            }
            text.push('\n');
        }
        text.push_str(&format!("\nMCP tool: {}\n", tool.mcp_name()));
        return Some(text);
    }
    // A browser command: its block of the general help, from its first
    // line to the next line that starts another command or a section.
    let general = help();
    let mut lines = general.lines().skip_while(|line| {
        !(line.starts_with("  ")
            && !line.starts_with("   ")
            && line[2..].split([' ', '|']).next() == Some(command))
    });
    let first = lines.next()?;
    let mut text = format!("Usage: bitter-cli agent {}\n", first.trim());
    for line in lines.take_while(|line| line.starts_with("   ")) {
        text.push_str(&format!("  {}\n", line.trim()));
    }
    text.push_str("\nRun `bitter-cli agent help` for every command and option.\n");
    Some(text)
}

/// Whether the words ask for help, before any `--`.
fn wants_help(words: &[String]) -> bool {
    words
        .iter()
        .take_while(|word| *word != "--")
        .any(|word| word == "--help" || word == "-h")
}

/// Takes `--name` out of the words. Returns whether it was there.
fn take_flag(words: &mut Vec<String>, name: &str) -> bool {
    let end = words
        .iter()
        .position(|word| word == "--")
        .unwrap_or(words.len());
    let before = words.len();
    let mut index = 0;
    words.retain(|word| {
        index += 1;
        index > end || word != name
    });
    words.len() != before
}

/// Takes `--name VALUE` or `--name=VALUE` out of the words.
fn take_value(words: &mut Vec<String>, names: &[&str]) -> Result<Option<String>, Failure> {
    let end = words
        .iter()
        .position(|word| word == "--")
        .unwrap_or(words.len());
    for index in 0..end {
        for name in names {
            if words[index] == *name {
                if index + 1 >= end {
                    return Err(Failure::usage(format!("{name} needs a value.")));
                }
                let value = words.remove(index + 1);
                words.remove(index);
                return Ok(Some(value));
            }
            if let Some(value) = words[index].strip_prefix(&format!("{name}=")) {
                let value = value.to_owned();
                words.remove(index);
                return Ok(Some(value));
            }
        }
    }
    Ok(None)
}

/// Takes `--hosts LIST` out of the words and checks the list.
fn hosts_option(words: &mut Vec<String>, name: &str) -> Result<Option<String>, Failure> {
    let Some(list) = take_value(words, &[name])? else {
        return Ok(None);
    };
    crate::protocol::parse_hosts(&list).map_err(Failure::usage)?;
    Ok(Some(list))
}

/// The limits and grants a browser is started with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct StartOptions {
    hosts: Option<String>,
    block_hosts: Option<String>,
    uploads: Option<String>,
    allow: Option<String>,
    profile: Option<String>,
    timezone: Option<String>,
    temporary: bool,
    owner: Option<u32>,
    scale: Option<u32>,
}

impl StartOptions {
    /// Takes `--hosts`, `--uploads`, `--allow`, `--yolo` and `--profile`
    /// out of the words.
    fn take(words: &mut Vec<String>) -> Result<Self, Failure> {
        let hosts = hosts_option(words, "--hosts")?;
        let block_hosts = hosts_option(words, "--block-hosts")?;
        let uploads = take_value(words, &["--uploads"])?;
        let yolo = take_flag(words, "--yolo");
        let allow = match (take_value(words, &["--allow"])?, yolo) {
            (Some(_), true) => {
                return Err(Failure::usage(
                    "--yolo grants everything already: give it or --allow, not both.",
                ));
            }
            (None, true) => Some("all".to_owned()),
            (allow, false) => allow,
        };
        let grants = allow
            .as_deref()
            .map(crate::protocol::Grant::parse_list)
            .transpose()
            .map_err(Failure::usage)?
            .unwrap_or_default();
        let profile = take_value(words, &["--profile"])?;
        if profile.is_some() && !grants.contains(&crate::protocol::Grant::Profile) {
            return Err(Failure::usage(
                "--profile lets a program drive one of your own profiles: it needs --allow \
                 profile (or --yolo).",
            ));
        }
        let timezone = take_value(words, &["--timezone"])?;
        if timezone
            .as_deref()
            .is_some_and(|zone| !crate::protocol::valid_time_zone(zone))
        {
            return Err(Failure::usage(
                "--timezone takes a time zone name such as America/Sao_Paulo or UTC.",
            ));
        }
        let scale = take_value(words, &["--scale"])?
            .map(|scale| {
                scale
                    .parse::<u32>()
                    .ok()
                    .filter(|scale| (1..=3).contains(scale))
                    .ok_or_else(|| Failure::usage("--scale takes 1, 2 or 3."))
            })
            .transpose()?;
        let temporary = take_flag(words, "--temporary");
        if temporary && profile.is_some() {
            return Err(Failure::usage(
                "--temporary makes a profile that is removed at the end: it does not go with \
                 --profile.",
            ));
        }
        let owner = take_value(words, &["--owner"])?
            .map(|pid| {
                pid.parse::<u32>()
                    .ok()
                    .filter(|pid| *pid > 1)
                    .ok_or_else(|| Failure::usage("--owner takes the id of a running process."))
            })
            .transpose()?;
        Ok(Self {
            hosts,
            block_hosts,
            uploads,
            allow,
            profile,
            timezone,
            temporary,
            owner,
            scale,
        })
    }
}

fn nothing_left(command: &str, words: &[String]) -> Result<(), Failure> {
    match words.first() {
        Some(word) => Err(Failure::usage(format!(
            "`{command}` does not take “{word}”."
        ))),
        None => Ok(()),
    }
}

struct Session<'a, 'b> {
    env: &'a mut Environment<'b>,
    json: bool,
    /// The named session the command is for, when one was given.
    name: Option<String>,
    /// The command is for the window the person let a program control.
    attached: bool,
}

impl Session<'_, '_> {
    /// The control directory of the session the command is for.
    fn directory(&self) -> Result<PathBuf, Failure> {
        let base = self.base()?;
        Ok(match &self.name {
            _ if self.attached => base.join(crate::paths::ATTACHED_DIR),
            Some(name) => crate::paths::session_dir(&base, name),
            None => base,
        })
    }

    fn base(&self) -> Result<PathBuf, Failure> {
        self.env.directory.clone().ok_or_else(|| Failure {
            code: EXIT_UNREACHABLE,
            kind: "not_running",
            message: "There is no place for the control socket: set XDG_RUNTIME_DIR, HOME or \
                      BITTER_AGENT_DIR."
                .to_owned(),
        })
    }

    fn connect(&self) -> Result<Client, Failure> {
        Ok(Client::connect(&self.directory()?, "bitter-cli agent")?)
    }

    fn start(&self, headless: bool, options: &StartOptions) -> Result<(Client, bool), Failure> {
        let directory = self.directory()?;
        Ok(connect_or_start(&Launch {
            browser: &self.env.browser,
            directory: &directory,
            headless,
            hosts: options.hosts.as_deref(),
            block_hosts: options.block_hosts.as_deref(),
            uploads: options.uploads.as_deref(),
            allow: options.allow.as_deref(),
            profile: options.profile.as_deref(),
            timezone: options.timezone.as_deref(),
            scale: options.scale,
            session: self.name.as_deref(),
            temporary: options.temporary,
            owner: options.owner,
            exclusive: false,
            context: None,
            wait: self.env.start_wait,
            client: "bitter-cli agent",
        })?)
    }

    /// Saves the session's cookies and local storage to a file, or
    /// loads them from one. The file holds what signs the person in, so
    /// it is theirs only and its content is never printed.
    fn state(&mut self, mut words: Vec<String>) -> Result<(), Failure> {
        let usage = || Failure::usage("Usage: bitter-cli agent state save FILE | load FILE");
        if words.len() != 2 {
            return Err(usage());
        }
        let path = words.remove(1);
        let io = |what: &str, error: std::io::Error| Failure {
            code: EXIT_FAILED,
            kind: "io",
            message: format!("{path} could not be {what}: {error}"),
        };
        match words[0].as_str() {
            "save" => {
                let mut result = self
                    .connect()?
                    .call("browser.state", json!({ "action": "save" }))?;
                let state = result
                    .as_object_mut()
                    .and_then(|result| result.remove("state"))
                    .unwrap_or(Value::Null);
                // A file of another mode is replaced, not written into.
                match std::fs::remove_file(&path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        return Err(io("replaced", error));
                    }
                    _ => {}
                }
                use std::os::unix::fs::OpenOptionsExt;
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)
                    .map_err(|error| io("written", error))?;
                file.write_all(format!("{state:#}\n").as_bytes())
                    .map_err(|error| io("written", error))?;
                result["path"] = json!(path);
                result["message"] = json!(format!(
                    "Saved {} cookie(s) and the storage of {} site(s), with {} IndexedDB \
                     database(s), {} cache(s) and {} service worker(s), to {path}. Keep the \
                     file to yourself: it signs in as you.",
                    result["cookies_saved"].as_u64().unwrap_or(0),
                    result["origins_saved"].as_u64().unwrap_or(0),
                    result["databases_saved"].as_u64().unwrap_or(0),
                    result["caches_saved"].as_u64().unwrap_or(0),
                    result["service_workers_saved"].as_u64().unwrap_or(0),
                ));
                if let Some(skipped) = result["indexed_db_skipped"].as_array() {
                    let named: Vec<String> = skipped
                        .iter()
                        .map(|site| {
                            format!(
                                "{} ({})",
                                site["origin"].as_str().unwrap_or(""),
                                site["databases"]
                                    .as_array()
                                    .or_else(|| site["cache entries"].as_array())
                                    .map(Vec::as_slice)
                                    .unwrap_or_default()
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        })
                        .collect();
                    let message = format!(
                        "{} Too large to save: {}.",
                        result["message"].as_str().unwrap_or(""),
                        named.join("; ")
                    );
                    result["message"] = json!(message);
                }
                self.print(&result)
            }
            "load" => {
                let text = std::fs::read_to_string(&path).map_err(|error| io("read", error))?;
                let state: Value = serde_json::from_str(&text).map_err(|error| Failure {
                    code: EXIT_FAILED,
                    kind: "io",
                    message: format!("{path} is not a storage state: {error}"),
                })?;
                let result = self
                    .connect()?
                    .call("browser.state", json!({ "action": "load", "state": state }))?;
                self.print(&result)
            }
            _ => Err(usage()),
        }
    }

    /// Asks the person, in the browser window that is open, to let this
    /// program control it, and waits for their answer.
    fn attach(&mut self) -> Result<(), Failure> {
        let directory = self.base()?.join(crate::paths::ATTACHED_DIR);
        let name = "bitter-cli agent";
        if Client::connect(&directory, name).is_ok() {
            return self.print(&json!({
                "attached": true,
                "message": "This window accepts automation already. Use --attached with the \
                            commands.",
            }));
        }
        let refused = directory.join(crate::paths::REFUSED_NAME);
        let _ = std::fs::remove_file(&refused);
        self.ask_window(&["--request-automation"])?;
        let started = std::time::Instant::now();
        loop {
            if Client::connect(&directory, name).is_ok() {
                return self.print(&json!({
                    "attached": true,
                    "message": "The window accepts automation, with the profile that is open \
                                in it. Use --attached with the commands; `--attached stop` ends it.",
                }));
            }
            if refused.exists() {
                let _ = std::fs::remove_file(&refused);
                return Err(Failure {
                    code: EXIT_FAILED,
                    kind: "unauthorized",
                    message: "The person refused: the window stays theirs alone.".to_owned(),
                });
            }
            self.waited_for_an_answer(started)?;
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Fails when the person has not answered the question in the window
    /// in time.
    fn waited_for_an_answer(&self, started: std::time::Instant) -> Result<(), Failure> {
        if started.elapsed() >= self.env.attach_wait {
            return Err(Failure {
                code: EXIT_FAILED,
                kind: "timeout",
                message: format!(
                    "Nobody answered the question in the browser window within {} seconds.",
                    self.env.attach_wait.as_secs()
                ),
            });
        }
        Ok(())
    }

    /// Copies the person's sign-ins of some sites into the `Agent`
    /// profile (or the profile of the session), after they allow it in
    /// the window of their own browser.
    fn sign_ins(&mut self, words: Vec<String>) -> Result<(), Failure> {
        if self.attached {
            return Err(Failure::usage(
                "`sign-ins` copies sign-ins into the Agent profile: it does not go with --attached.",
            ));
        }
        let [list] = words.as_slice() else {
            return Err(Failure::usage(
                "Usage: bitter-cli agent sign-ins HOSTS, such as github.com,npmjs.com",
            ));
        };
        let hosts = crate::protocol::parse_sign_in_hosts(list).map_err(Failure::usage)?;
        let base = self.base()?;
        let file = base.join(crate::paths::SIGN_INS_NAME);
        let refused = base.join(crate::paths::SIGN_INS_REFUSED_NAME);
        for old in [&file, &refused] {
            let _ = std::fs::remove_file(old);
        }
        self.ask_window(&["--share-sign-ins", &hosts.join(",")])?;
        let started = std::time::Instant::now();
        let text = loop {
            if let Ok(text) = std::fs::read_to_string(&file) {
                let _ = std::fs::remove_file(&file);
                break text;
            }
            if refused.exists() {
                let _ = std::fs::remove_file(&refused);
                return Err(Failure {
                    code: EXIT_FAILED,
                    kind: "unauthorized",
                    message: "The person refused, or their sign-ins could not be read: nothing \
                              was copied."
                        .to_owned(),
                });
            }
            self.waited_for_an_answer(started)?;
            std::thread::sleep(Duration::from_millis(100));
        };
        let state: Value = serde_json::from_str(&text).map_err(|error| Failure {
            code: EXIT_FAILED,
            kind: "internal",
            message: format!("The browser shared something that is not a storage state: {error}"),
        })?;
        let shared = state["cookies"].as_array().map_or(0, Vec::len);
        if shared == 0 {
            return self.print(&json!({
                "message": format!(
                    "Your profile has no cookies of {}: sign in there first.",
                    hosts.join(", ")
                ),
                "cookies_stored": 0,
            }));
        }
        // A browser started here only to store them ends again.
        let (mut client, started) = self.start(true, &StartOptions::default())?;
        let stored = client.call("browser.state", json!({ "action": "load", "state": state }));
        if started {
            let _ = client.call("browser.quit", json!({}));
        }
        let mut result = stored?;
        result["message"] = json!(format!(
            "Copied {} cookie(s) of {} into the profile {}. Programs that drive it can now act \
             as you there, until you sign out in it.",
            result["cookies_stored"].as_u64().unwrap_or(0),
            hosts.join(", "),
            client.browser["profile"].as_str().unwrap_or("Agent"),
        ));
        self.print(&result)
    }

    /// Hands a question to the browser window the person has open:
    /// `bitter-ui` with `arguments` passes it on and ends.
    fn ask_window(&self, arguments: &[&str]) -> Result<(), Failure> {
        let asked = std::process::Command::new(&self.env.browser)
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .output()
            .map_err(|error| Failure {
                code: EXIT_UNREACHABLE,
                kind: "not_running",
                message: format!(
                    "The browser {} could not be started: {error}",
                    self.env.browser.display()
                ),
            })?;
        if !asked.status.success() {
            // The browser's own words, among what its libraries print.
            let output = String::from_utf8_lossy(&asked.stderr);
            let said = output
                .lines()
                .rev()
                .find_map(|line| line.strip_prefix("bitter-ui: "))
                .unwrap_or("")
                .trim();
            return Err(Failure {
                code: EXIT_UNREACHABLE,
                kind: "not_running",
                message: if said.is_empty() {
                    "No Bitter Browser window could be asked.".to_owned()
                } else {
                    said.to_owned()
                },
            });
        }
        Ok(())
    }

    /// Lists the sessions and says which of them have a browser.
    fn sessions(&mut self) -> Result<(), Failure> {
        let base = self.base()?;
        let mut sessions = Vec::new();
        let places = std::iter::once((None, base.clone())).chain(
            crate::paths::session_names(&base)
                .into_iter()
                .map(|name| (Some(name.clone()), crate::paths::session_dir(&base, &name))),
        );
        for (name, directory) in places {
            let info = Client::connect(&directory, "bitter-cli agent")
                .ok()
                .and_then(|mut client| client.call("browser.info", json!({})).ok());
            if info.is_none() && name.is_some() {
                // What a stopped browser leaves is an empty directory.
                let _ = std::fs::remove_file(directory.join(crate::paths::LOG_NAME));
                let _ = std::fs::remove_dir(&directory);
                continue;
            }
            let Some(info) = info else { continue };
            sessions.push(json!({
                "session": name,
                "profile": info["profile"],
                "headless": info["headless"],
                "tabs": info["tabs"],
            }));
        }
        if self.json {
            return self.print(&json!({ "sessions": sessions }));
        }
        let lines: Vec<String> = sessions
            .iter()
            .map(|session| {
                format!(
                    "{}  profile {}, {} tab(s){}",
                    session["session"].as_str().unwrap_or("(default)"),
                    session["profile"].as_str().unwrap_or("?"),
                    session["tabs"].as_u64().unwrap_or(0),
                    if session["headless"] == true {
                        ", headless"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        self.print(&json!({ "message": if lines.is_empty() {
            "No browser with automation on is running.".to_owned()
        } else {
            lines.join("\n")
        } }))
    }

    /// Prints a result: JSON on one line, or text for a person.
    fn print(&mut self, result: &Value) -> Result<(), Failure> {
        if self.json {
            writeln!(self.env.output, "{result}")?;
        } else {
            writeln!(self.env.output, "{}", render(result))?;
        }
        Ok(())
    }

    fn run(&mut self, command: &str, mut words: Vec<String>) -> Result<(), Failure> {
        if self.attached && matches!(command, "start" | "fetch") {
            return Err(Failure::usage(format!(
                "`{command}` starts a browser of its own: it does not go with --attached."
            )));
        }
        if !matches!(command, "help" | "--help" | "-h") && wants_help(&words) {
            let text = command_help(command).ok_or_else(|| {
                Failure::usage(format!(
                    "There is no command `{command}`. Run `bitter-cli agent help` for the list."
                ))
            })?;
            write!(self.env.output, "{text}")?;
            return Ok(());
        }
        match command {
            "help" | "--help" | "-h" => {
                match words.first().and_then(|name| command_help(name)) {
                    Some(text) => write!(self.env.output, "{text}")?,
                    None => write!(self.env.output, "{}", help())?,
                }
                Ok(())
            }
            "start" => {
                let headless = take_flag(&mut words, "--headless");
                let options = StartOptions::take(&mut words)?;
                nothing_left(command, &words)?;
                let (client, started) = self.start(headless, &options)?;
                if !started && options != StartOptions::default() {
                    return Err(Failure {
                        code: EXIT_FAILED,
                        kind: "already_running",
                        message: "A browser with automation on is running already, so its \
                                  limits and grants cannot be changed. Stop it first with `bitter-cli agent stop`."
                            .to_owned(),
                    });
                }
                let mut result = client.browser.clone();
                result["message"] = json!(if started {
                    "The browser is running with automation on."
                } else {
                    "A browser with automation on was running already."
                });
                result["started"] = json!(started);
                self.print(&result)
            }
            "stop" => {
                nothing_left(command, &words)?;
                let result = match self.connect() {
                    Ok(mut client) => client.call("browser.quit", json!({}))?,
                    Err(Failure {
                        kind: "not_running",
                        ..
                    }) => json!({ "message": "No browser with automation on is running." }),
                    Err(other) => return Err(other),
                };
                self.print(&result)
            }
            "status" => {
                nothing_left(command, &words)?;
                let info = self.connect()?.call("browser.info", json!({}))?;
                if self.json {
                    return self.print(&info);
                }
                let text = |name: &str| info.get(name).and_then(Value::as_str).unwrap_or("?");
                let message = format!(
                    "Bitter Browser {} with automation on, profile {}, {} tab(s){}.",
                    text("version"),
                    text("profile"),
                    info["tabs"].as_u64().unwrap_or(0),
                    if info["headless"] == true {
                        ", headless"
                    } else {
                        ""
                    },
                );
                self.print(&json!({ "message": message }))
            }
            "sessions" => {
                nothing_left(command, &words)?;
                self.sessions()
            }
            "attach" => {
                nothing_left(command, &words)?;
                self.attach()
            }
            "completions" => {
                let script = match words.as_slice() {
                    [shell] => crate::docs::completions(shell),
                    _ => None,
                }
                .ok_or_else(|| {
                    Failure::usage("Usage: bitter-cli agent completions bash|zsh|fish")
                })?;
                write!(self.env.output, "{script}")?;
                Ok(())
            }
            "man" | "reference" => {
                nothing_left(command, &words)?;
                let text = if command == "man" {
                    crate::docs::man_page()
                } else {
                    crate::docs::reference()
                };
                write!(self.env.output, "{text}")?;
                Ok(())
            }
            "fetch" => self.fetch(words),
            "sign-ins" => self.sign_ins(words),
            "mcp" => self.mcp(words),
            "state" => self.state(words),
            "har" => {
                let output = take_value(&mut words, &["--output", "-o"])?
                    .unwrap_or_else(|| DEFAULT_HAR.to_owned());
                let tool = find("network").expect("the tool exists");
                let mut arguments = tool.arguments(&words).map_err(Failure::usage)?;
                arguments["headers"] = json!(true);
                let network = self.connect()?.call(tool.method, arguments)?;
                let started = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs());
                let document = crate::har::document(&network, &iso_time(started));
                let count = document["log"]["entries"].as_array().map_or(0, Vec::len);
                std::fs::write(&output, format!("{document:#}\n")).map_err(|error| Failure {
                    code: EXIT_FAILED,
                    kind: "io",
                    message: format!("{output} could not be written: {error}"),
                })?;
                self.print(&json!({
                    "message": format!("Saved {output} ({count} requests)."),
                    "path": output,
                    "requests": count,
                }))
            }
            "body"
                if words
                    .iter()
                    .any(|word| word == "-o" || word.starts_with("--output")) =>
            {
                let output = take_value(&mut words, &["--output", "-o"])?
                    .ok_or_else(|| Failure::usage("-o needs a value."))?;
                let tool = find("body").expect("the tool exists");
                let arguments = tool.arguments(&words).map_err(Failure::usage)?;
                let result = self.connect()?.call(tool.method, arguments)?;
                let bytes = result
                    .get("base64")
                    .and_then(Value::as_str)
                    .and_then(base64::decode)
                    .ok_or_else(|| Failure {
                        code: EXIT_FAILED,
                        kind: "internal",
                        message: "The browser sent no body.".to_owned(),
                    })?;
                std::fs::write(&output, &bytes).map_err(|error| Failure {
                    code: EXIT_FAILED,
                    kind: "io",
                    message: format!("{output} could not be written: {error}"),
                })?;
                self.print(&json!({
                    "message": format!("Saved {output} ({} bytes).", bytes.len()),
                    "path": output,
                    "bytes": bytes.len(),
                }))
            }
            "video" if words.iter().any(|word| word == "stop") => {
                let output = take_value(&mut words, &["--output", "-o"])?
                    .unwrap_or_else(|| DEFAULT_VIDEO.to_owned());
                let tool = find("video").expect("the tool exists");
                let arguments = tool.arguments(&words).map_err(Failure::usage)?;
                let result = self.connect()?.call(tool.method, arguments)?;
                let bytes = result
                    .get("video_base64")
                    .and_then(Value::as_str)
                    .and_then(base64::decode)
                    .ok_or_else(|| Failure {
                        code: EXIT_FAILED,
                        kind: "internal",
                        message: "The browser sent no video.".to_owned(),
                    })?;
                std::fs::write(&output, &bytes).map_err(|error| Failure {
                    code: EXIT_FAILED,
                    kind: "io",
                    message: format!("{output} could not be written: {error}"),
                })?;
                let seconds = result["duration_ms"].as_u64().unwrap_or(0) as f64 / 1000.0;
                self.print(&json!({
                    "message": format!(
                        "Saved {output} ({seconds:.1} s, {} pictures, {} by {} pixels).",
                        result["frames"], result["width"], result["height"]
                    ),
                    "path": output,
                    "bytes": bytes.len(),
                    "frames": result["frames"],
                    "duration_ms": result["duration_ms"],
                }))
            }
            "trace" if words.first().is_some_and(|word| word == "stop") => {
                let output = take_value(&mut words, &["--output", "-o"])?
                    .unwrap_or_else(|| DEFAULT_TRACE.to_owned());
                let tool = find("trace").expect("the tool exists");
                let arguments = tool.arguments(&words).map_err(Failure::usage)?;
                let mut trace = self.connect()?.call(tool.method, arguments)?;
                let folder = PathBuf::from(&output);
                let written = save_trace(&folder, &mut trace).map_err(|error| Failure {
                    code: EXIT_FAILED,
                    kind: "io",
                    message: format!("The trace could not be written to {output}: {error}"),
                })?;
                self.print(&json!({
                    "message": format!(
                        "Saved {written} steps to {output} (open {output}/index.html)."
                    ),
                    "path": output,
                    "steps": written,
                }))
            }
            "screenshot" | "pdf" => {
                let format = words
                    .iter()
                    .position(|word| word == "--format")
                    .and_then(|index| words.get(index + 1))
                    .map(String::as_str)
                    .or_else(|| words.iter().find_map(|word| word.strip_prefix("--format=")));
                let picture = match format {
                    Some("jpeg" | "jpg") => "bitter-screenshot.jpg",
                    Some("webp") => "bitter-screenshot.webp",
                    _ => DEFAULT_SCREENSHOT,
                };
                let (default, field, what) = if command == "pdf" {
                    (DEFAULT_PDF, "pdf_base64", "document")
                } else {
                    (picture, "image_base64", "picture")
                };
                let output = take_value(&mut words, &["--output", "-o"])?
                    .unwrap_or_else(|| default.to_owned());
                let tool = find(command).expect("the tool exists");
                let arguments = tool.arguments(&words).map_err(Failure::usage)?;
                let result = self.connect()?.call(tool.method, arguments)?;
                let bytes = result
                    .get(field)
                    // A browser of an earlier version names PNG pictures so.
                    .or_else(|| result.get("png_base64").filter(|_| command != "pdf"))
                    .and_then(Value::as_str)
                    .and_then(base64::decode)
                    .ok_or_else(|| Failure {
                        code: EXIT_FAILED,
                        kind: "internal",
                        message: format!("The browser sent no {what}."),
                    })?;
                std::fs::write(&output, &bytes).map_err(|error| Failure {
                    code: EXIT_FAILED,
                    kind: "io",
                    message: format!("{output} could not be written: {error}"),
                })?;
                if command == "pdf" {
                    return self.print(&json!({
                        "message": format!("Saved {output} ({} bytes).", bytes.len()),
                        "path": output,
                        "bytes": bytes.len(),
                    }));
                }
                let (width, height) = (&result["width"], &result["height"]);
                self.print(&json!({
                    "message": format!("Saved {output} ({width} by {height} pixels)."),
                    "path": output,
                    "width": width,
                    "height": height,
                }))
            }
            name => {
                let tool = find(name).ok_or_else(|| {
                    Failure::usage(format!(
                        "There is no command “{name}”. See `bitter-cli agent help`."
                    ))
                })?;
                let arguments = tool.arguments(&words).map_err(Failure::usage)?;
                let result = self.connect()?.call(tool.method, arguments)?;
                self.print(&result)
            }
        }
    }

    /// Opens one address, prints the page and closes the tab. A browser
    /// started for this is stopped again.
    fn fetch(&mut self, mut words: Vec<String>) -> Result<(), Failure> {
        let dump = take_value(&mut words, &["--dump"])?.unwrap_or_else(|| "markdown".to_owned());
        if !["markdown", "text", "html", "snapshot"].contains(&dump.as_str()) {
            return Err(Failure::usage(
                "--dump must be one of: markdown, text, html, snapshot.",
            ));
        }
        let max_chars = take_value(&mut words, &["--max-chars"])?;
        let open = find("open").expect("the tool exists");
        let mut arguments = open.arguments(&words).map_err(Failure::usage)?;
        arguments["background"] = json!(true);
        let read = if dump == "snapshot" {
            "snapshot"
        } else {
            "read"
        };
        let mut read_words = Vec::new();
        if let Some(max_chars) = max_chars {
            read_words.extend(["--max-chars".to_owned(), max_chars]);
        }
        let read = find(read).expect("the tool exists");
        let mut read_arguments = read.arguments(&read_words).map_err(Failure::usage)?;
        if dump != "snapshot" {
            read_arguments["format"] = json!(dump);
        }

        let (mut client, started) = self.start(true, &StartOptions::default())?;
        let outcome = (|| {
            let opened = client.call(open.method, arguments)?;
            read_arguments["tab"] = opened["tab"].clone();
            let page = client.call(read.method, read_arguments);
            let _ = client.call("tabs.close", json!({ "tab": opened["tab"] }));
            page
        })();
        if started {
            let _ = client.call("browser.quit", json!({}));
        }
        self.print(&outcome?)
    }

    fn mcp(&mut self, mut words: Vec<String>) -> Result<(), Failure> {
        let headless = take_flag(&mut words, "--headless");
        // A window the person let this program into is used as it is.
        let no_start = take_flag(&mut words, "--no-start") || self.attached;
        let own = take_flag(&mut words, "--own");
        let keep = take_flag(&mut words, "--keep");
        let exclusive = take_flag(&mut words, "--exclusive");
        // Each server works in a client context of its own: it sees and
        // uses only the tabs it opened, so two agents on one browser do
        // not navigate each other's pages. --shared, and a window the
        // person let this program into, use every tab.
        let shared = take_flag(&mut words, "--shared") || self.attached;
        // Start the browser with the server instead of at the first tool
        // call, so that call does not wait for it.
        let prewarm = take_flag(&mut words, "--prewarm");
        let context = (!shared).then(|| format!("mcp-{}", std::process::id()));
        let http = take_value(&mut words, &["--http"])?
            .map(|port| {
                port.parse::<u16>().map_err(|_| {
                    Failure::usage("--http takes a port from 0 to 65535; 0 is any free port.")
                })
            })
            .transpose()?;
        let read_only = take_flag(&mut words, "--read-only");
        let caps = take_value(&mut words, &["--caps"])?;
        let options = StartOptions::take(&mut words)?;
        nothing_left("mcp", &words)?;
        let groups = match (read_only, caps) {
            (true, Some(_)) => {
                return Err(Failure::usage("Give --read-only or --caps, not both."));
            }
            (true, None) => vec![Group::Read],
            (false, None) => Group::ALL.to_vec(),
            (false, Some(list)) => {
                let mut groups = Vec::new();
                for name in list
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                {
                    let group = Group::parse(name).ok_or_else(|| {
                        Failure::usage(format!(
                            "“{name}” is not a tool group. The groups are: read, navigate, input, \
                             script, network."
                        ))
                    })?;
                    if !groups.contains(&group) {
                        groups.push(group);
                    }
                }
                if groups.is_empty() {
                    return Err(Failure::usage("--caps needs at least one tool group."));
                }
                groups
            }
        };
        if own && (no_start || options.owner.is_some() || keep) {
            return Err(Failure::usage(
                "--own ends the browser this server starts with the server: it does not go \
                 with --no-start, --owner or --keep.",
            ));
        }
        // A browser this server starts ends with it, so a client that
        // crashes leaves nothing behind. --keep leaves it running, and
        // --owner names another process to end with.
        if prewarm && no_start {
            return Err(Failure::usage(
                "--prewarm starts the browser with the server: it does not go with --no-start \
                 or --attached.",
            ));
        }
        let owner = match options.owner {
            Some(owner) => Some(owner),
            None if keep || no_start => None,
            None => Some(std::process::id()),
        };
        let directory = self.directory()?;
        let token_directory = directory.clone();
        let session = self.name.clone();
        let (browser, wait) = (self.env.browser.clone(), self.env.start_wait);
        // The browser starts at once in the background; the first tool
        // call waits for that start instead of making a second one.
        let warming = std::sync::Mutex::new(prewarm.then(|| {
            let (browser, directory, session, options) = (
                browser.clone(),
                directory.clone(),
                session.clone(),
                options.clone(),
            );
            std::thread::spawn(move || {
                let started = connect_or_start(&Launch {
                    browser: &browser,
                    directory: &directory,
                    headless,
                    hosts: options.hosts.as_deref(),
                    block_hosts: options.block_hosts.as_deref(),
                    uploads: options.uploads.as_deref(),
                    allow: options.allow.as_deref(),
                    profile: options.profile.as_deref(),
                    timezone: options.timezone.as_deref(),
                    scale: options.scale,
                    session: session.as_deref(),
                    temporary: options.temporary,
                    owner,
                    exclusive: false,
                    context: None,
                    wait,
                    client: "bitter-cli agent mcp (prewarm)",
                });
                // A failure is told at the first tool call, which tries
                // again.
                drop(started);
            })
        }));
        // A server for each worker of the HTTP transport, and the one of
        // standard input and output: each has its own connection.
        let make = |subscriptions: bool| {
            let (directory, browser, session, groups, context, warming) = (
                &directory,
                &browser,
                &session,
                groups.clone(),
                &context,
                &warming,
            );
            let options = &options;
            mcp::Server::new(
                mcp::Options {
                    groups,
                    subscriptions,
                },
                move || {
                    let started = warming
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take();
                    if let Some(started) = started {
                        let _ = started.join();
                    }
                    if no_start {
                        return Client::connect_in(
                            directory,
                            "bitter-cli agent mcp",
                            exclusive,
                            context.as_deref(),
                        );
                    }
                    connect_or_start(&Launch {
                        browser,
                        directory,
                        headless,
                        hosts: options.hosts.as_deref(),
                        block_hosts: options.block_hosts.as_deref(),
                        uploads: options.uploads.as_deref(),
                        allow: options.allow.as_deref(),
                        profile: options.profile.as_deref(),
                        timezone: options.timezone.as_deref(),
                        scale: options.scale,
                        session: session.as_deref(),
                        temporary: options.temporary,
                        owner,
                        exclusive,
                        context: context.as_deref(),
                        wait,
                        client: "bitter-cli agent mcp",
                    })
                    .map(|(client, _)| client)
                },
            )
        };
        let Some(port) = http else {
            make(true).serve(self.env.input, self.env.output)?;
            return Ok(());
        };
        let listener = crate::mcp_http::listen(port).map_err(|error| Failure {
            code: EXIT_FAILED,
            kind: "io",
            message: format!("Port {port} of this machine cannot be listened on: {error}"),
        })?;
        let (token, file) = crate::mcp_http::new_token(&token_directory)?;
        // To the error output: the standard output may be read by a
        // program that expects only what it asked for.
        writeln!(
            self.env.errors,
            "MCP over HTTP: http://127.0.0.1:{}{}\nThe token for `Authorization: Bearer` is in {}",
            listener.local_addr()?.port(),
            crate::mcp_http::ENDPOINT,
            file.display()
        )?;
        // One client for itself is one connection to the browser.
        let workers = if exclusive {
            1
        } else {
            crate::mcp_http::WORKERS
        };
        crate::mcp_http::serve(
            &|| make(false),
            &listener,
            &token,
            workers,
            self.env.http_limit,
            !exclusive,
        )?;
        Ok(())
    }
}

/// Runs `bitter-cli agent` with the words after `agent`. Returns the
/// exit status.
pub fn run(args: &[String], env: &mut Environment) -> i32 {
    let mut words = args.to_vec();
    let json = take_flag(&mut words, "--json");
    if words.is_empty() {
        let _ = write!(env.errors, "{}", help());
        return EXIT_USAGE;
    }
    let name = match take_value(&mut words, &["--session"]) {
        Ok(name) => name,
        Err(failure) => {
            let _ = writeln!(env.errors, "bitter-cli agent: {}", failure.message);
            return failure.code;
        }
    };
    if name
        .as_deref()
        .is_some_and(|name| !crate::paths::valid_session_name(name))
    {
        let _ = writeln!(
            env.errors,
            "bitter-cli agent: --session takes a name of 1 to 32 letters, digits, - and _."
        );
        return EXIT_USAGE;
    }
    let attached = take_flag(&mut words, "--attached");
    if attached && name.is_some() {
        let _ = writeln!(
            env.errors,
            "bitter-cli agent: --attached is the window you were let into, --session a browser \
             of its own: give one of them."
        );
        return EXIT_USAGE;
    }
    if words.is_empty() {
        let _ = write!(env.errors, "{}", help());
        return EXIT_USAGE;
    }
    let command = words.remove(0);
    let mut session = Session {
        env,
        json,
        name,
        attached,
    };
    match session.run(&command, words) {
        Ok(()) => EXIT_OK,
        Err(failure) => {
            if json {
                let error =
                    json!({ "error": { "kind": failure.kind, "message": failure.message } });
                let _ = writeln!(session.env.output, "{error}");
            }
            let _ = writeln!(session.env.errors, "bitter-cli agent: {}", failure.message);
            failure.code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::testing::FakeBrowser;
    use crate::protocol::{ErrorKind, RpcError};
    use std::path::Path;

    /// Runs the command line and returns the status, the output and the
    /// error output.
    fn run_in(
        directory: Option<&Path>,
        browser: &Path,
        line: &str,
        input: &str,
    ) -> (i32, String, String) {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let mut input = std::io::Cursor::new(input.to_owned());
        let status = run(
            &args,
            &mut Environment {
                directory: directory.map(Path::to_owned),
                browser: browser.to_owned(),
                start_wait: Duration::from_millis(400),
                attach_wait: Duration::from_millis(600),
                http_limit: Some(0),
                input: &mut input,
                output: &mut output,
                errors: &mut errors,
            },
        );
        (
            status,
            String::from_utf8(output).unwrap(),
            String::from_utf8(errors).unwrap(),
        )
    }

    fn agent(browser: &FakeBrowser, line: &str) -> (i32, String, String) {
        run_in(
            Some(browser.path()),
            Path::new("/nonexistent/bitter-ui"),
            line,
            "",
        )
    }

    fn browser() -> FakeBrowser {
        FakeBrowser::start(|method, params| match method {
            "browser.info" => Ok(json!({
                "version": "1.2.3", "profile": "Agent", "tabs": 2, "headless": true,
            })),
            "browser.quit" => Ok(json!({ "message": "The browser is closing." })),
            "tabs.list" => Ok(json!({ "tabs": [
                { "id": "t1", "title": "One", "url": "https://one.example/", "active": true },
            ] })),
            "tabs.open" => Ok(json!({ "tab": "t7", "title": "Seven", "url": params["url"] })),
            "tabs.close" => Ok(json!({ "message": "Closed." })),
            "page.read" => Ok(json!({
                "content": format!("{} of {}", params["format"], params["tab"]),
                "truncated": false,
            })),
            "page.snapshot" => Ok(json!({ "snapshot": "- text: hi", "truncated": false })),
            "page.click" => Err(RpcError::new(ErrorKind::NoSuchElement, "No element e9.")),
            "page.screenshot" if params["full_page"] == true => Ok(json!({ "width": 1 })),
            "page.pdf" => Ok(json!({ "pdf_base64": "JVBERg==" })),
            "page.video" if params["action"] == "stop" && params["tab"] == "t9" => {
                Ok(json!({ "frames": 0 }))
            }
            "page.video" if params["action"] == "stop" => Ok(json!({
                "video_base64": "GkXfow==", "mime": "video/webm", "frames": 25,
                "duration_ms": 2500, "width": 640, "height": 480,
            })),
            "page.network" => Ok(json!({ "requests": [
                { "id": 1, "method": "GET", "url": "https://a.example/", "status": 200,
                  "mime": "text/html", "size": 3, "started_ms": 1, "duration_ms": 2,
                  "headers_given": params["headers"] },
            ] })),
            "page.body" if params["id"] == 9 => Ok(json!({ "size": 0 })),
            "page.body" => Ok(json!({ "base64": "aGk=", "text": "hi", "size": 2 })),
            "page.screenshot" if params["format"] == "jpeg" => Ok(json!({
                "image_base64": "/9j/", "mime": "image/jpeg", "width": 8, "height": 6,
            })),
            "page.screenshot" => Ok(json!({ "png_base64": "iVBORw==", "width": 8, "height": 6 })),
            "browser.trace" if params["action"] == "stop" => Ok(json!({ "steps": [
                { "at_ms": 5, "call": "Navigate", "outcome": "ok", "url": "https://a.example/?<x>",
                  "image_base64": "/9j/" },
                { "at_ms": 9, "call": "Click", "outcome": "no_such_element: No element e9.", "url": "" },
                { "at_ms": 12, "call": "Snapshot", "outcome": "ok", "url": "https://a.example/",
                  "image_base64": "iVBORw==" },
            ] })),
            _ => Ok(json!({ "message": "ok" })),
        })
    }

    #[test]
    fn tools_print_text_or_json() {
        let browser = browser();
        assert_eq!(
            agent(&browser, "tabs"),
            (
                0,
                "* t1  One  https://one.example/\n".to_owned(),
                String::new()
            )
        );
        let (status, output, _) = agent(&browser, "tabs --json");
        assert_eq!(status, 0);
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap()["tabs"][0]["id"],
            "t1"
        );
        assert_eq!(agent(&browser, "goto https://a.example --tab t1").1, "ok\n");
        assert_eq!(
            browser.calls().last().unwrap(),
            &(
                "page.navigate".to_owned(),
                json!({ "url": "https://a.example", "tab": "t1" })
            )
        );
        assert_eq!(agent(&browser, "snapshot").1, "- text: hi\n");
    }

    #[test]
    fn failures_have_their_own_exit_status() {
        let browser = browser();
        let (status, output, errors) = agent(&browser, "click e9");
        assert_eq!((status, output.as_str()), (EXIT_FAILED, ""));
        assert_eq!(errors, "bitter-cli agent: No element e9.\n");
        let (status, output, _) = agent(&browser, "click e9 --json");
        assert_eq!(status, EXIT_FAILED);
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap(),
            json!({ "error": { "kind": "no_such_element", "message": "No element e9." } })
        );

        for line in [
            "fly",
            "click",
            "tabs extra",
            "stop now",
            "start --loud",
            "status x",
            "start --hosts ftp://a.example",
            "start --block-hosts a/b",
            "start --allow everything",
            "start --timezone /etc/passwd",
            "start --scale 9",
            "start --scale 0",
            "start --scale two",
            "start --yolo --allow files",
            "start --profile Work",
            "start --allow files --profile Work",
            "start --temporary --yolo --profile Work",
            "start --owner soon",
            "start --owner 1",
            "mcp --own --no-start",
            "mcp --http",
            "mcp --http 70000",
            "mcp --own --owner 77",
            "mcp --own --keep",
            "--session",
            "--session a/b tabs",
            "sessions now",
            "attach now",
            "--attached --session shop tabs",
            "--attached start",
            "--attached mcp --own",
            "--attached fetch https://a.example/",
            "completions",
            "completions powershell",
            "man page",
            "state",
            "state keep file",
            "state save",
            "state save a b",
            "mcp --hosts",
        ] {
            let (status, _, errors) = agent(&browser, line);
            assert_eq!(status, EXIT_USAGE, "{line}: {errors}");
            assert!(errors.starts_with("bitter-cli agent: "), "{errors}");
        }
        let (status, output, errors) = agent(&browser, "");
        assert_eq!((status, output.as_str()), (EXIT_USAGE, ""));
        assert!(errors.starts_with("Usage: bitter-cli agent COMMAND"));

        let empty = tempfile::tempdir().unwrap();
        let nowhere = Path::new("/nonexistent/bitter-ui");
        let (status, _, errors) = run_in(Some(empty.path()), nowhere, "tabs", "");
        assert_eq!(status, EXIT_UNREACHABLE);
        assert!(errors.contains("bitter-cli agent start"), "{errors}");
        let (status, _, errors) = run_in(None, nowhere, "tabs", "");
        assert_eq!(status, EXIT_UNREACHABLE);
        assert!(errors.contains("XDG_RUNTIME_DIR"), "{errors}");
        let (status, output, _) = run_in(Some(empty.path()), nowhere, "status --json", "");
        assert_eq!(status, EXIT_UNREACHABLE);
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap()["error"]["kind"],
            "not_running"
        );
        // A browser that cannot be started.
        let (status, _, errors) = run_in(Some(empty.path()), nowhere, "start", "");
        assert_eq!(status, EXIT_UNREACHABLE);
        assert!(errors.contains("could not be started"), "{errors}");
    }

    #[test]
    fn help_lists_every_command() {
        let browser = browser();
        for line in ["help", "--help", "-h"] {
            let (status, output, errors) = agent(&browser, line);
            assert_eq!((status, errors.as_str()), (0, ""));
            for tool in TOOLS {
                assert!(
                    output.contains(&format!("  {}\n", tool.usage())),
                    "{}",
                    tool.name
                );
            }
            for word in [
                "start [--headless] [--hosts LIST] [--uploads DIR] [--allow GRANTS | --yolo]",
                "stop",
                "status",
                "fetch URL",
                "mcp [--read-only]",
            ] {
                assert!(output.contains(word), "{word}");
            }
        }
        assert!(browser.calls().is_empty());
    }

    #[test]
    fn every_command_prints_its_usage_with_help() {
        let browser = browser();
        // Every tool, with --help, -h or after `help`, and never reaching
        // the browser.
        for tool in TOOLS {
            for line in [
                format!("{} --help", tool.name),
                format!("{} -h", tool.name),
                format!("help {}", tool.name),
            ] {
                let (status, output, errors) = agent(&browser, &line);
                assert_eq!((status, errors.as_str()), (0, ""), "{line}");
                assert!(
                    output.starts_with(&format!("Usage: bitter-cli agent {}", tool.usage())),
                    "{line}: {output}"
                );
                assert!(output.contains(tool.summary), "{line}");
                assert!(output.contains(&tool.mcp_name()), "{line}");
            }
        }
        let (_, fill, _) = agent(&browser, "fill-form --help");
        assert!(fill.contains("FIELDS"), "{fill}");
        assert!(fill.contains("--tab"), "{fill}");
        // The browser commands, from their lines of the general help.
        for (command, expected) in [
            ("mcp", "--exclusive"),
            ("start", "--owner PID"),
            ("stop", "Close that browser"),
            ("status", "Say whether it runs"),
            ("sessions", "List the sessions"),
            ("attach", "--attached"),
            ("completions", "bash|zsh|fish"),
            ("man", "manual page"),
            ("state", "load FILE"),
            ("fetch", "--dump"),
            ("har", "HAR file"),
        ] {
            let (status, output, errors) = agent(&browser, &format!("{command} --help"));
            assert_eq!((status, errors.as_str()), (0, ""), "{command}");
            assert!(
                output.starts_with(&format!("Usage: bitter-cli agent {command}")),
                "{command}: {output}"
            );
            assert!(output.contains(expected), "{command}: {output}");
            assert!(!output.contains("Tabs and pages:"), "{command}: {output}");
        }
        // An unknown command is wrong usage, with or without --help.
        let (status, _, errors) = agent(&browser, "nothing-like-this --help");
        assert_eq!(status, 2, "{errors}");
        assert!(errors.contains("There is no command"), "{errors}");
        assert!(browser.calls().is_empty());
    }

    #[test]
    fn the_browser_is_started_stopped_and_described() {
        let browser = browser();
        let (status, output, _) = agent(&browser, "start");
        assert_eq!(status, 0);
        assert_eq!(
            output,
            "A browser with automation on was running already.\n"
        );
        let (_, output, _) = agent(&browser, "start --headless --json");
        let started: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(started["started"], false);
        assert_eq!(started["browser"], "test");
        assert_eq!(
            agent(&browser, "start --yolo --profile Work").0,
            EXIT_FAILED
        );
        // A running browser keeps the limits it was started with.
        let (status, _, errors) = agent(&browser, "start --hosts example.org");
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("Stop it first"), "{errors}");

        assert_eq!(
            agent(&browser, "status").1,
            "Bitter Browser 1.2.3 with automation on, profile Agent, 2 tab(s), headless.\n"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&agent(&browser, "status --json").1).unwrap()["tabs"],
            2
        );
        assert_eq!(agent(&browser, "stop").1, "The browser is closing.\n");

        let empty = tempfile::tempdir().unwrap();
        let (status, output, _) = run_in(Some(empty.path()), Path::new("/nonexistent"), "stop", "");
        assert_eq!(
            (status, output.as_str()),
            (0, "No browser with automation on is running.\n")
        );
    }

    #[test]
    fn a_screenshot_goes_to_a_file() {
        let browser = browser();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("page.png");
        let (status, output, _) = agent(&browser, &format!("screenshot -o {}", file.display()));
        assert_eq!(status, 0);
        assert_eq!(
            output,
            format!("Saved {} (8 by 6 pixels).\n", file.display())
        );
        assert_eq!(std::fs::read(&file).unwrap(), [0x89, b'P', b'N', b'G']);
        let (_, output, _) = agent(
            &browser,
            &format!("screenshot --output={} --json", file.display()),
        );
        let saved: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(saved["path"], file.display().to_string());
        assert_eq!(saved["width"], 8);

        let (status, _, errors) = agent(&browser, "screenshot -o /nonexistent/dir/page.png");
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("could not be written"), "{errors}");
        let (status, _, errors) = agent(&browser, "screenshot --full-page");
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("sent no picture"), "{errors}");
        let document = folder.path().join("page.pdf");
        let (status, output, _) = agent(&browser, &format!("pdf -o {}", document.display()));
        assert_eq!(status, 0);
        assert_eq!(output, format!("Saved {} (4 bytes).\n", document.display()));
        assert_eq!(std::fs::read(&document).unwrap(), b"%PDF");
        // A video is saved where -o says.
        let video = folder.path().join("run.webm");
        let (status, output, _) = agent(&browser, &format!("video stop -o {}", video.display()));
        assert_eq!(status, 0);
        assert_eq!(
            output,
            format!(
                "Saved {} (2.5 s, 25 pictures, 640 by 480 pixels).\n",
                video.display()
            )
        );
        assert_eq!(std::fs::read(&video).unwrap(), [0x1a, 0x45, 0xdf, 0xa3]);
        let (status, _, errors) = agent(&browser, "video stop --tab t9");
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("sent no video"), "{errors}");
        let (status, _, errors) = agent(
            &browser,
            &format!("video stop -o {}", "/nonexistent/dir/run.webm"),
        );
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("could not be written"), "{errors}");
        let (status, output, _) = agent(&browser, "video start --fps 5");
        assert_eq!((status, output.as_str()), (0, "ok\n"));
        let (status, _, errors) = agent(&browser, "screenshot -o");
        assert_eq!(status, EXIT_USAGE);
        assert!(errors.contains("-o needs a value"), "{errors}");
    }

    #[test]
    fn the_network_list_is_saved_as_har_and_a_body_as_a_file() {
        let browser = browser();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("net.har");
        let (status, output, _) = agent(&browser, &format!("har -o {}", file.display()));
        assert_eq!(status, 0);
        assert_eq!(output, format!("Saved {} (1 requests).\n", file.display()));
        let har: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            har["log"]["entries"][0]["request"]["url"],
            "https://a.example/"
        );
        assert!(
            har["log"]["entries"][0]["startedDateTime"]
                .as_str()
                .unwrap()
                .ends_with('Z')
        );
        // The list is asked for with its headers.
        assert_eq!(browser.calls()[0].1, json!({ "headers": true }));
        assert_eq!(
            agent(&browser, "har -o /nonexistent/dir/x.har").0,
            EXIT_FAILED
        );

        assert_eq!(agent(&browser, "body 1").1, "hi\n");
        let saved = folder.path().join("body.bin");
        let (status, output, _) = agent(&browser, &format!("body 1 -o {}", saved.display()));
        assert_eq!(
            (status, output),
            (0, format!("Saved {} (2 bytes).\n", saved.display()))
        );
        assert_eq!(std::fs::read(&saved).unwrap(), b"hi");
        let (status, _, errors) = agent(&browser, &format!("body 9 -o {}", saved.display()));
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("sent no body"), "{errors}");
        assert_eq!(
            agent(&browser, "body 1 -o /nonexistent/dir/b").0,
            EXIT_FAILED
        );

        assert_eq!(iso_time(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_time(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_time(1_796_601_600 + 3661), "2026-12-07T01:01:01Z");
    }

    #[test]
    fn a_trace_is_saved_as_a_folder_and_pictures_in_their_format() {
        let browser = browser();
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(agent(&browser, "trace start").0, 0);
        let target = folder.path().join("run");
        let (status, output, _) = agent(&browser, &format!("trace stop -o {}", target.display()));
        assert_eq!(status, 0);
        assert!(
            output.starts_with(&format!("Saved 3 steps to {}", target.display())),
            "{output}"
        );
        assert_eq!(
            std::fs::read(target.join("step-001.jpg")).unwrap(),
            [0xff, 0xd8, 0xff]
        );
        assert!(!target.join("step-002.jpg").exists());
        // A picture that is a PNG is saved as one.
        assert!(
            std::fs::read(target.join("step-003.png"))
                .unwrap()
                .starts_with(b"\x89PNG")
        );
        let trace: Value =
            serde_json::from_str(&std::fs::read_to_string(target.join("trace.json")).unwrap())
                .unwrap();
        assert_eq!(trace["steps"][0]["image"], "step-001.jpg");
        assert!(trace["steps"][0].get("image_base64").is_none());
        let page = std::fs::read_to_string(target.join("index.html")).unwrap();
        assert!(
            page.contains("<h1>Trace: 3 steps</h1>") && page.contains("?&lt;x&gt;"),
            "{page}"
        );
        assert_eq!(
            agent(&browser, "trace stop -o /proc/nowhere/x").0,
            EXIT_FAILED
        );

        let picture = folder.path().join("p.jpg");
        let (status, _, _) = agent(
            &browser,
            &format!("screenshot --format jpeg -o {}", picture.display()),
        );
        assert_eq!(status, 0);
        assert_eq!(std::fs::read(&picture).unwrap(), [0xff, 0xd8, 0xff]);
    }

    #[test]
    fn fetch_prints_one_page_and_closes_its_tab() {
        let browser = browser();
        let (status, output, _) = agent(&browser, "fetch https://a.example");
        assert_eq!((status, output.as_str()), (0, "\"markdown\" of \"t7\"\n"));
        let methods: Vec<String> = browser
            .calls()
            .into_iter()
            .map(|(method, _)| method)
            .collect();
        // The browser was running: it is not stopped.
        assert_eq!(methods, ["tabs.open", "page.read", "tabs.close"]);
        assert_eq!(
            browser.calls()[0].1,
            json!({ "url": "https://a.example", "background": true })
        );

        let (_, output, _) = agent(
            &browser,
            "fetch https://a.example --dump text --max-chars 9",
        );
        assert_eq!(output, "\"text\" of \"t7\"\n");
        assert_eq!(
            browser.calls()[4].1,
            json!({ "format": "text", "max_chars": 9, "tab": "t7" })
        );
        assert_eq!(
            agent(&browser, "fetch https://a.example --dump=snapshot").1,
            "- text: hi\n"
        );
        for line in [
            "fetch",
            "fetch https://a.example --dump pdf",
            "fetch https://a.example --dump",
        ] {
            assert_eq!(agent(&browser, line).0, EXIT_USAGE, "{line}");
        }
    }

    #[test]
    fn the_storage_state_goes_to_a_private_file_and_back_without_being_printed() {
        use std::os::unix::fs::PermissionsExt;
        let state = json!({
            "version": 1,
            "cookies": [{ "name": "sid", "value": "s3cret", "domain": "a.example" }],
            "origins": [],
        });
        let saved = state.clone();
        let browser = FakeBrowser::start(move |method, params| match method {
            "browser.state" if params["action"] == "save" => Ok(json!({
                "cookies_saved": 1, "origins_saved": 0, "state": saved,
            })),
            "browser.state" if params["state"]["cookies"][0]["value"] == "s3cret" => {
                Ok(json!({ "message": "Stored 1 cookie(s)." }))
            }
            _ => Err(RpcError::invalid("unexpected")),
        });
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("state.json");
        // An earlier file that others could read is replaced.
        std::fs::write(&file, "old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        for line in ["state save", "state save --json"] {
            let (status, output, errors) = agent(&browser, &format!("{line} {}", file.display()));
            assert_eq!(status, 0, "{errors}");
            assert!(output.contains("Saved 1 cookie(s)"), "{output}");
            assert!(!output.contains("s3cret"), "{output}");
        }
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap(),
            state
        );
        let (status, output, _) = agent(&browser, &format!("state load {}", file.display()));
        assert_eq!((status, output.as_str()), (0, "Stored 1 cookie(s).\n"));

        std::fs::write(&file, "not json").unwrap();
        let (status, _, errors) = agent(&browser, &format!("state load {}", file.display()));
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("is not a storage state"), "{errors}");
        let (status, _, errors) = agent(&browser, "state load /nonexistent/state.json");
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("could not be read"), "{errors}");
        let (status, _, errors) = agent(&browser, "state save /nonexistent/dir/state.json");
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("could not be written"), "{errors}");
    }

    #[test]
    fn completions_the_manual_page_and_the_reference_are_printed() {
        let browser = browser();
        for shell in crate::docs::SHELLS {
            let (status, output, _) = agent(&browser, &format!("completions {shell}"));
            assert_eq!(status, 0);
            assert_eq!(Some(output), crate::docs::completions(shell));
        }
        assert_eq!(agent(&browser, "man").1, crate::docs::man_page());
        assert_eq!(agent(&browser, "reference").1, crate::docs::reference());
        // The help names every command of the command line itself.
        for command in crate::docs::COMMANDS {
            assert!(
                command.name == "help" || help().contains(command.name),
                "{}",
                command.name
            );
        }
    }

    #[test]
    fn the_scale_is_taken_from_one_to_three() {
        let take = |line: &str| {
            let mut words: Vec<String> = line.split_whitespace().map(String::from).collect();
            match StartOptions::take(&mut words) {
                Ok(options) => Ok((options.scale, words)),
                Err(failure) => Err((failure.code, failure.message)),
            }
        };
        assert_eq!(take("--scale 2"), Ok((Some(2), Vec::new())));
        assert_eq!(
            take("--scale 1 --headless"),
            Ok((Some(1), vec!["--headless".to_owned()]))
        );
        assert_eq!(take("--headless").map(|(scale, _)| scale), Ok(None));
        for bad in ["--scale 4", "--scale 0", "--scale -1", "--scale x"] {
            assert_eq!(
                take(bad),
                Err((EXIT_USAGE, "--scale takes 1, 2 or 3.".to_owned())),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_window_is_attached_to_when_the_person_allows_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("control");
        let attached = base.join(crate::paths::ATTACHED_DIR);
        crate::paths::prepare_dir(&attached).unwrap();
        // A stand-in for the browser: it records that it was asked, and
        // does what its first word says the person answered.
        // Each stand-in gets its own file: writing over one that was just
        // run can fail with "Text file busy" while it is still open.
        let made = std::cell::Cell::new(0);
        let binary = |body: &str| {
            made.set(made.get() + 1);
            let path = root.path().join(format!("fake-browser-{}", made.get()));
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let attach = |browser: &Path| run_in(Some(&base), browser, "attach", "");

        // No window is open: the browser says so, and so does the command.
        let none = binary(
            "echo 'MESA: a warning' >&2; echo 'bitter-ui: No Bitter Browser window is open.' >&2; \
             exit 3",
        );
        let (status, _, errors) = attach(&none);
        assert_eq!(status, EXIT_UNREACHABLE);
        assert_eq!(
            errors,
            "bitter-cli agent: No Bitter Browser window is open.\n"
        );
        assert_eq!(
            attach(Path::new("/nonexistent/bitter-ui")).0,
            EXIT_UNREACHABLE
        );
        let wordless = binary("exit 3");
        assert_eq!(
            attach(&wordless).2,
            "bitter-cli agent: No Bitter Browser window could be asked.\n"
        );

        // The person refuses.
        let refusing = binary(&format!(
            "echo \"$@\" > {}/asked; : > {}/refused",
            root.path().display(),
            attached.display()
        ));
        let (status, _, errors) = attach(&refusing);
        assert_eq!(status, EXIT_FAILED, "{errors}");
        assert!(errors.contains("The person refused"), "{errors}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("asked"))
                .unwrap()
                .trim(),
            "--request-automation"
        );
        assert!(!attached.join("refused").exists());

        // Nobody answers.
        let silent = binary("exit 0");
        let (status, _, errors) = attach(&silent);
        assert_eq!(status, EXIT_FAILED);
        assert!(errors.contains("Nobody answered"), "{errors}");

        // The person allows: the window listens in its own place.
        let window = FakeBrowser::start_in(&attached, |method, _| match method {
            "tabs.list" => Ok(json!({ "tabs": [
                { "id": "w1", "title": "Mail", "url": "https://mail.example/", "active": true },
            ] })),
            "browser.quit" => Ok(json!({ "message": "Automation of this window ended." })),
            _ => Ok(Value::Null),
        });
        let (status, output, errors) = attach(&silent);
        assert_eq!(status, 0, "{errors}");
        assert!(output.contains("accepts automation"), "{output}");
        let (_, output, _) = run_in(Some(&base), &silent, "attach --json", "");
        assert_eq!(
            serde_json::from_str::<Value>(&output).unwrap()["attached"],
            true
        );
        let with = |line: &str| run_in(Some(&base), &silent, line, "");
        assert!(with("--attached tabs").1.contains("w1  Mail"));
        assert!(with("tabs --attached").1.contains("w1  Mail"));
        assert_eq!(
            with("--attached stop").1,
            "Automation of this window ended.\n"
        );
        // Without the flag, commands go to the default session, which has
        // no browser here.
        assert_eq!(with("tabs").0, EXIT_UNREACHABLE);
        drop(window);
    }

    #[test]
    fn sign_ins_are_copied_after_the_person_allows_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("control");
        crate::paths::prepare_dir(&base).unwrap();
        // Each stand-in gets its own file: writing over one that was just
        // run can fail with "Text file busy" while it is still open.
        let made = std::cell::Cell::new(0);
        let binary = |body: &str| {
            made.set(made.get() + 1);
            let path = root.path().join(format!("fake-browser-{}", made.get()));
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let shared = base.join(crate::paths::SIGN_INS_NAME);
        let refused = base.join(crate::paths::SIGN_INS_REFUSED_NAME);
        let sign_ins = |browser: &Path, line: &str| run_in(Some(&base), browser, line, "");

        for line in [
            "sign-ins",
            "sign-ins a b",
            "sign-ins com",
            "--attached sign-ins github.com",
        ] {
            let (status, _, errors) = sign_ins(Path::new("/nonexistent"), line);
            assert_eq!(status, EXIT_USAGE, "{line}: {errors}");
        }
        // The person refuses; the question names the sites, cleaned up.
        let refusing = binary(&format!(
            "echo \"$@\" > {}/asked; : > {}",
            root.path().display(),
            refused.display()
        ));
        let (status, _, errors) = sign_ins(&refusing, "sign-ins GitHub.com,https://npmjs.com:443");
        assert_eq!(status, EXIT_FAILED, "{errors}");
        assert!(errors.contains("refused"), "{errors}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("asked"))
                .unwrap()
                .trim(),
            "--share-sign-ins github.com,npmjs.com"
        );
        assert!(!refused.exists());

        // The person allows: the cookies go into the running Agent
        // session, and the file is gone.
        let state = json!({ "version": 1, "origins": [], "cookies": [
            { "name": "user_session", "value": "s3cret", "domain": "github.com", "path": "/",
              "secure": true, "http_only": true, "expires": 4_102_444_800_u64 },
        ] });
        let allowing = binary(&format!("cat > {} <<'END'\n{state}\nEND", shared.display()));
        let agent_session = FakeBrowser::start_in(&base, |method, params| match method {
            "browser.state" if params["action"] == "load" => Ok(json!({
                "cookies_stored": params["state"]["cookies"].as_array().unwrap().len(),
                "message": "Stored.",
            })),
            _ => Ok(Value::Null),
        });
        let (status, output, errors) = sign_ins(&allowing, "sign-ins github.com");
        assert_eq!(status, 0, "{errors}");
        assert!(
            output.contains("Copied 1 cookie(s) of github.com"),
            "{output}"
        );
        assert!(!output.contains("s3cret"), "{output}");
        assert!(!shared.exists());
        let loaded = agent_session.calls();
        assert_eq!(loaded.last().unwrap().0, "browser.state");
        assert_eq!(
            loaded.last().unwrap().1["state"]["cookies"][0]["value"],
            "s3cret"
        );

        // A profile without cookies of the site: nothing to store.
        let empty = binary(&format!(
            "echo '{{\"version\": 1, \"cookies\": [], \"origins\": []}}' > {}",
            shared.display()
        ));
        let (status, output, _) = sign_ins(&empty, "sign-ins github.com");
        assert_eq!(status, 0);
        assert!(output.contains("sign in there first"), "{output}");
        drop(agent_session);
    }

    #[test]
    fn every_way_a_call_fails_has_a_status_and_a_kind() {
        let of = |error: ClientError| {
            let failure = Failure::from(error);
            (failure.code, failure.kind)
        };
        assert_eq!(
            of(ClientError::NotRunning("x".to_owned())),
            (EXIT_UNREACHABLE, "not_running")
        );
        assert_eq!(
            of(ClientError::Connection("x".to_owned())),
            (EXIT_UNREACHABLE, "connection")
        );
        assert_eq!(of(ClientError::Cancelled), (EXIT_FAILED, "cancelled"));
        assert_eq!(
            of(ClientError::Rpc(RpcError::new(ErrorKind::Busy, "x"))),
            (EXIT_FAILED, "busy")
        );
        let failure = Failure::from(std::io::Error::other("disk full"));
        assert_eq!(
            (failure.code, failure.kind, failure.message.as_str()),
            (EXIT_FAILED, "io", "disk full")
        );
    }

    #[test]
    fn mcp_over_http_says_when_its_port_is_taken() {
        let browser = browser();
        let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let (status, _, errors) = agent(&browser, &format!("mcp --http {port} --no-start"));
        assert_eq!(status, EXIT_FAILED);
        assert!(
            errors.contains(&format!(
                "Port {port} of this machine cannot be listened on"
            )),
            "{errors}"
        );
    }

    #[test]
    fn sessions_have_their_own_browser_beside_the_others() {
        let main = browser();
        let named = crate::paths::session_dir(main.path(), "shop");
        crate::paths::prepare_dir(&named).unwrap();
        let shop = FakeBrowser::start_in(&named, |method, _| match method {
            "browser.info" => Ok(json!({ "profile": "Agent shop", "tabs": 1, "headless": false })),
            "tabs.list" => Ok(json!({ "tabs": [
                { "id": "s1", "title": "Shop", "url": "https://shop.example/", "active": true },
            ] })),
            _ => Ok(Value::Null),
        });
        // What a stopped session left behind is cleared away.
        let stale = crate::paths::session_dir(main.path(), "old");
        crate::paths::prepare_dir(&stale).unwrap();
        std::fs::write(stale.join(crate::paths::LOG_NAME), "").unwrap();

        assert!(agent(&main, "tabs").1.contains("t1  One"));
        assert!(agent(&main, "--session shop tabs").1.contains("s1  Shop"));
        assert!(agent(&main, "tabs --session=shop").1.contains("s1  Shop"));
        assert_eq!(
            agent(&main, "sessions").1,
            "(default)  profile Agent, 2 tab(s), headless\nshop  profile Agent shop, 1 tab(s)\n"
        );
        assert!(!stale.exists());
        let (_, output, _) = agent(&main, "sessions --json");
        let listed: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(listed["sessions"][1]["session"], "shop");
        assert_eq!(listed["sessions"][0]["session"], Value::Null);
        // A session without a browser is not reached, and none is listed
        // where nothing runs.
        assert_eq!(agent(&main, "--session other tabs").0, EXIT_UNREACHABLE);
        drop(shop);
        let empty = tempfile::tempdir().unwrap();
        let (status, output, _) = run_in(
            Some(empty.path()),
            Path::new("/nonexistent"),
            "sessions",
            "",
        );
        assert_eq!(
            (status, output.as_str()),
            (0, "No browser with automation on is running.\n")
        );
        assert_eq!(
            run_in(None, Path::new("/nonexistent"), "sessions", "").0,
            EXIT_UNREACHABLE
        );
    }

    #[test]
    fn mcp_prewarm_starts_the_browser_with_the_server() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let control = folder.path().join("control");
        let started = folder.path().join("started");
        // A browser that notes its start and never listens.
        let program = folder.path().join("bitter-ui");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho \"$@\" > {}\nexec sleep 5\n",
                started.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        // The client says nothing: without --prewarm, nothing starts.
        let (status, _, errors) = run_in(Some(&control), &program, "mcp --headless", "");
        assert_eq!(status, 0, "{errors}");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!started.exists());
        // With it, the browser starts before any tool call, with the
        // server as its owner.
        let (status, _, errors) = run_in(Some(&control), &program, "mcp --headless --prewarm", "");
        assert_eq!(status, 0, "{errors}");
        let began = std::time::Instant::now();
        while !started.exists() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let arguments = std::fs::read_to_string(&started).unwrap();
        assert!(arguments.contains("--automation --headless"), "{arguments}");
        assert!(
            arguments.contains(&format!("--automation-owner {}", std::process::id())),
            "{arguments}"
        );
        let (status, _, errors) = run_in(Some(&control), &program, "mcp --prewarm --no-start", "");
        assert_eq!(status, EXIT_USAGE);
        assert!(errors.contains("--prewarm starts the browser"), "{errors}");
    }

    #[test]
    fn mcp_serves_the_chosen_tools() {
        let browser = browser();
        let list = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n";
        let names = |line: &str| {
            let (status, output, errors) =
                run_in(Some(browser.path()), Path::new("/nonexistent"), line, list);
            assert_eq!(status, 0, "{errors}");
            let answer: Value = serde_json::from_str(&output).unwrap();
            answer["result"]["tools"].as_array().unwrap().len()
        };
        assert_eq!(names("mcp"), TOOLS.len());
        let of = |group: Group| TOOLS.iter().filter(|tool| tool.group == group).count();
        assert_eq!(names("mcp --read-only"), of(Group::Read));
        assert_eq!(
            names("mcp --caps read,script,read"),
            of(Group::Read) + of(Group::Script)
        );
        assert_eq!(names("mcp --caps=navigate --headless"), of(Group::Navigate));

        // Over HTTP it says where it listens and where its token is.
        let (status, output, errors) = run_in(
            Some(browser.path()),
            Path::new("/nonexistent"),
            "mcp --http 0 --no-start",
            "",
        );
        assert_eq!((status, output.as_str()), (0, ""), "{errors}");
        assert!(
            errors.starts_with("MCP over HTTP: http://127.0.0.1:"),
            "{errors}"
        );
        let token = browser.path().join(crate::mcp_http::TOKEN_NAME);
        assert!(
            errors.trim_end().ends_with(&token.display().to_string()),
            "{errors}"
        );
        assert_eq!(std::fs::read_to_string(token).unwrap().len(), 64);

        let call = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"browser_tabs\"}}\n";
        let (_, output, _) = run_in(Some(browser.path()), Path::new("/nonexistent"), "mcp", call);
        assert!(output.contains("t1  One"), "{output}");
        // Without a browser and without leave to start one, the call
        // fails as a tool result.
        let empty = tempfile::tempdir().unwrap();
        let (status, output, _) = run_in(
            Some(empty.path()),
            Path::new("/nonexistent"),
            "mcp --no-start",
            call,
        );
        assert_eq!(status, 0);
        assert!(output.contains("\"isError\":true"), "{output}");
        let (_, output, _) = run_in(Some(empty.path()), Path::new("/nonexistent"), "mcp", call);
        assert!(output.contains("could not be started"), "{output}");

        for line in [
            "mcp --read-only --caps read",
            "mcp --caps fly",
            "mcp --caps ,",
            "mcp --caps",
            "mcp extra",
        ] {
            let (status, _, _) = run_in(Some(browser.path()), Path::new("/nonexistent"), line, "");
            assert_eq!(status, EXIT_USAGE, "{line}");
        }
    }

    #[test]
    fn options_after_two_dashes_are_values() {
        let browser = browser();
        assert_eq!(agent(&browser, "fill e1 -- --json").0, 0);
        assert_eq!(
            browser.calls()[0].1,
            json!({ "target": "e1", "value": "--json" })
        );
    }
}
