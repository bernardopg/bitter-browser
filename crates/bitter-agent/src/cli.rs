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
            let name = format!("step-{:03}.jpg", index + 1);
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

/// What the command line works with. Tests give their own.
pub struct Environment<'a> {
    /// The control directory, when the environment names one.
    pub directory: Option<PathBuf>,
    /// The `bitter-ui` binary to start.
    pub browser: PathBuf,
    /// How long a started browser may take to answer.
    pub start_wait: Duration,
    pub input: &'a mut dyn BufRead,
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
         [--profile NAME]\n                         \
         Start the browser with automation on; with --hosts, pages\n                         \
         load only from these hosts and their subdomains; with\n                         \
         --uploads, files of that folder can be given to pages.\n                         \
         --allow grants more: permissions, files, browser-pages,\n                         \
         uploads, profile; --yolo grants all of them.\n                         \
         --timezone ZONE sets the time zone pages are told\n  \
         stop                   Close that browser\n  \
         status                 Say whether it runs, and what it has open\n  \
         fetch URL [--dump markdown|text|html|snapshot] [--max-chars N] [--timeout-ms N]\n                         \
         Print one page and leave nothing open\n  \
         mcp [--read-only] [--caps GROUPS] [--headless] [--hosts LIST] [--no-start]\n                         \
         Serve the Model Context Protocol on standard input and output\n\n\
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
         -o, --output FILE      Where `screenshot`, `pdf`, `har` and `body` write their file\n\n\
         Tool groups for --caps: read, navigate, input, script, network.\n\
         Exit status: 0 done, 1 the browser refused or failed, 2 wrong usage,\n\
         3 no browser could be reached.\n",
    );
    text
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
fn hosts_option(words: &mut Vec<String>) -> Result<Option<String>, Failure> {
    let Some(list) = take_value(words, &["--hosts"])? else {
        return Ok(None);
    };
    crate::protocol::parse_hosts(&list).map_err(Failure::usage)?;
    Ok(Some(list))
}

/// The limits and grants a browser is started with.
#[derive(Debug, Default, PartialEq, Eq)]
struct StartOptions {
    hosts: Option<String>,
    uploads: Option<String>,
    allow: Option<String>,
    profile: Option<String>,
    timezone: Option<String>,
}

impl StartOptions {
    /// Takes `--hosts`, `--uploads`, `--allow`, `--yolo` and `--profile`
    /// out of the words.
    fn take(words: &mut Vec<String>) -> Result<Self, Failure> {
        let hosts = hosts_option(words)?;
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
        Ok(Self {
            hosts,
            uploads,
            allow,
            profile,
            timezone,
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
}

impl Session<'_, '_> {
    fn directory(&self) -> Result<PathBuf, Failure> {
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
            uploads: options.uploads.as_deref(),
            allow: options.allow.as_deref(),
            profile: options.profile.as_deref(),
            timezone: options.timezone.as_deref(),
            wait: self.env.start_wait,
            client: "bitter-cli agent",
        })?)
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
        match command {
            "help" | "--help" | "-h" => {
                write!(self.env.output, "{}", help())?;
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
            "fetch" => self.fetch(words),
            "mcp" => self.mcp(words),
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
        let no_start = take_flag(&mut words, "--no-start");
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
        let directory = self.directory()?;
        let (browser, wait) = (self.env.browser.clone(), self.env.start_wait);
        let mut server = mcp::Server::new(mcp::Options { groups }, move || {
            if no_start {
                return Client::connect(&directory, "bitter-cli agent mcp");
            }
            connect_or_start(&Launch {
                browser: &browser,
                directory: &directory,
                headless,
                hosts: options.hosts.as_deref(),
                uploads: options.uploads.as_deref(),
                allow: options.allow.as_deref(),
                profile: options.profile.as_deref(),
                timezone: options.timezone.as_deref(),
                wait,
                client: "bitter-cli agent mcp",
            })
            .map(|(client, _)| client)
        });
        server.serve(self.env.input, self.env.output)?;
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
    let command = words.remove(0);
    let mut session = Session { env, json };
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
            "start --hosts https://a.example",
            "start --allow everything",
            "start --timezone /etc/passwd",
            "start --yolo --allow files",
            "start --profile Work",
            "start --allow files --profile Work",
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
            output.starts_with(&format!("Saved 2 steps to {}", target.display())),
            "{output}"
        );
        assert_eq!(
            std::fs::read(target.join("step-001.jpg")).unwrap(),
            [0xff, 0xd8, 0xff]
        );
        assert!(!target.join("step-002.jpg").exists());
        let trace: Value =
            serde_json::from_str(&std::fs::read_to_string(target.join("trace.json")).unwrap())
                .unwrap();
        assert_eq!(trace["steps"][0]["image"], "step-001.jpg");
        assert!(trace["steps"][0].get("image_base64").is_none());
        let page = std::fs::read_to_string(target.join("index.html")).unwrap();
        assert!(
            page.contains("<h1>Trace: 2 steps</h1>") && page.contains("?&lt;x&gt;"),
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
