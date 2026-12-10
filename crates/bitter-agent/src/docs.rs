//! What is written from the list of commands and tools: shell
//! completions, the manual page and the tool reference.
//!
//! The files are kept in the repository (`crates/bitter-agent/data` and
//! `docs/agent-tools.md`) so packages install them without running the
//! launcher. A test compares them with what this module writes; after a
//! change to a command, run
//! `BITTER_UPDATE_DOCS=1 cargo test -p bitter-agent generated_files`.

use crate::tools::{Group, Kind, TOOLS, Tool};

/// A command of `bitter-cli agent` that is not a tool of the browser.
pub struct Command {
    pub name: &'static str,
    pub usage: &'static str,
    pub summary: &'static str,
    /// The options to complete.
    pub options: &'static [&'static str],
    /// The words to complete after the command.
    pub words: &'static [&'static str],
}

const START_OPTIONS: &[&str] = &[
    "--headless",
    "--hosts",
    "--block-hosts",
    "--uploads",
    "--allow",
    "--yolo",
    "--profile",
    "--temporary",
    "--owner",
    "--timezone",
    "--scale",
];

/// The commands of the command line itself.
pub static COMMANDS: &[Command] = &[
    Command {
        name: "start",
        usage: "start [--headless] [--hosts LIST] [--block-hosts LIST] [--uploads DIR] [--allow GRANTS | --yolo] \
                [--profile NAME | --temporary] [--owner PID] [--timezone ZONE] [--scale N]",
        summary: "Start the browser with automation on, or report that one is running.",
        options: START_OPTIONS,
        words: &[],
    },
    Command {
        name: "stop",
        usage: "stop",
        summary: "Close that browser.",
        options: &[],
        words: &[],
    },
    Command {
        name: "status",
        usage: "status",
        summary: "Say whether it runs, with its version, profile and tab count.",
        options: &[],
        words: &[],
    },
    Command {
        name: "sessions",
        usage: "sessions",
        summary: "List the sessions that have a browser.",
        options: &[],
        words: &[],
    },
    Command {
        name: "attach",
        usage: "attach",
        summary: "Ask the person, in the browser window that is open, to let this program \
                  control it. Commands then take --attached.",
        options: &[],
        words: &[],
    },
    Command {
        name: "sign-ins",
        usage: "sign-ins HOSTS",
        summary: "Copy your sign-ins of these sites, such as github.com,npmjs.com, from the \
                  browser window you have open into the Agent profile, after you allow it in \
                  that window.",
        options: &[],
        words: &[],
    },
    Command {
        name: "state",
        usage: "state save FILE | load FILE",
        summary: "Save the cookies and the local storage and IndexedDB databases of the \
                  sites to a file for you only, or load them into the session.",
        options: &[],
        words: &["save", "load"],
    },
    Command {
        name: "fetch",
        usage: "fetch URL [--dump markdown|text|html|snapshot] [--max-chars N] [--timeout-ms N]",
        summary: "Print one page and leave nothing open.",
        options: &["--dump", "--max-chars", "--timeout-ms"],
        words: &[],
    },
    Command {
        name: "mcp",
        usage: "mcp [--read-only] [--caps GROUPS] [--headless] [--no-start] [--keep] [--exclusive] \
                [--shared] [--prewarm] [--http PORT] [the options of start]",
        summary: "Serve the Model Context Protocol on standard input and output. The server \
                  uses only the tabs it opens, unless --shared is given.",
        options: &[
            "--read-only",
            "--caps",
            "--no-start",
            "--own",
            "--keep",
            "--exclusive",
            "--shared",
            "--prewarm",
            "--http",
            "--headless",
            "--hosts",
            "--block-hosts",
            "--uploads",
            "--allow",
            "--yolo",
            "--profile",
            "--temporary",
            "--owner",
            "--timezone",
            "--scale",
        ],
        words: &[],
    },
    Command {
        name: "har",
        usage: "har [-o FILE] [--tab TAB]",
        summary: "Save the network list of the tab as a HAR file.",
        options: &["--output", "--tab"],
        words: &[],
    },
    Command {
        name: "completions",
        usage: "completions bash|zsh|fish",
        summary: "Print the completion script of a shell.",
        options: &[],
        words: &["bash", "zsh", "fish"],
    },
    Command {
        name: "man",
        usage: "man",
        summary: "Print the manual page, in the format of man.",
        options: &[],
        words: &[],
    },
    Command {
        name: "reference",
        usage: "reference",
        summary: "Print the reference of the tools, in Markdown.",
        options: &[],
        words: &[],
    },
    Command {
        name: "help",
        usage: "help",
        summary: "Print the list of commands.",
        options: &[],
        words: &[],
    },
];

/// The options every command takes.
const GLOBAL_OPTIONS: &[&str] = &["--json", "--session", "--attached"];

/// The shells that have a completion script.
pub const SHELLS: [&str; 3] = ["bash", "zsh", "fish"];

/// The options of a tool on the command line.
fn tool_options(tool: &Tool) -> Vec<String> {
    let mut options: Vec<String> = tool
        .params
        .iter()
        .filter(|param| !param.positional)
        .map(crate::tools::Param::option)
        .collect();
    if ["screenshot", "pdf", "body", "trace", "video"].contains(&tool.name) {
        options.push("--output".to_owned());
    }
    options
}

/// The words a tool takes by position, when they are a fixed choice.
fn tool_words(tool: &Tool) -> Vec<&'static str> {
    tool.params
        .iter()
        .filter(|param| param.positional)
        .flat_map(|param| match param.kind {
            Kind::Switch => vec!["on", "off"],
            _ => param.choices.to_vec(),
        })
        .collect()
}

/// Every command with its summary, options and fixed words.
fn entries() -> Vec<(&'static str, &'static str, Vec<String>, Vec<&'static str>)> {
    let mut entries: Vec<_> = COMMANDS
        .iter()
        .map(|command| {
            (
                command.name,
                command.summary,
                command
                    .options
                    .iter()
                    .map(|option| (*option).to_owned())
                    .collect(),
                command.words.to_vec(),
            )
        })
        .collect();
    entries.extend(
        TOOLS
            .iter()
            .map(|tool| (tool.name, tool.title, tool_options(tool), tool_words(tool))),
    );
    entries
}

/// The completion script of a shell, or nothing for an unknown shell.
pub fn completions(shell: &str) -> Option<String> {
    match shell {
        "bash" => Some(bash()),
        "zsh" => Some(zsh()),
        "fish" => Some(fish()),
        _ => None,
    }
}

fn bash() -> String {
    let entries = entries();
    let names: Vec<&str> = entries.iter().map(|entry| entry.0).collect();
    let mut cases = String::new();
    for (name, _, options, words) in &entries {
        cases.push_str(&format!(
            "        {name}) options=\"{}\"; words=\"{}\" ;;\n",
            options.join(" "),
            words.join(" ")
        ));
    }
    format!(
        "# bash completion for bitter-cli. Written by `bitter-cli agent completions bash`.\n\
         _bitter_cli() {{\n    \
             local cur=${{COMP_WORDS[COMP_CWORD]}} command= options= words= i\n    \
             COMPREPLY=()\n    \
             if [[ ${{COMP_WORDS[1]}} != agent ]]; then\n        \
                 if [[ $COMP_CWORD -eq 1 ]]; then\n            \
                     COMPREPLY=($(compgen -W \"agent --help --version\" -- \"$cur\"))\n        \
                 fi\n        \
                 return\n    \
             fi\n    \
             for ((i = 2; i < COMP_CWORD; i++)); do\n        \
                 case ${{COMP_WORDS[i]}} in\n            \
                     --session) ((i++)) ;;\n            \
                     -*) ;;\n            \
                     *) command=${{COMP_WORDS[i]}}; break ;;\n        \
                 esac\n    \
             done\n    \
             if [[ -z $command ]]; then\n        \
                 COMPREPLY=($(compgen -W \"{names} {global}\" -- \"$cur\"))\n        \
                 return\n    \
             fi\n    \
             case $command in\n\
         {cases}    \
             esac\n    \
             if [[ $cur == -* ]]; then\n        \
                 COMPREPLY=($(compgen -W \"$options {global}\" -- \"$cur\"))\n    \
             elif [[ -n $words ]]; then\n        \
                 COMPREPLY=($(compgen -W \"$words\" -- \"$cur\"))\n    \
             else\n        \
                 COMPREPLY=($(compgen -f -- \"$cur\"))\n    \
             fi\n\
         }}\n\
         complete -F _bitter_cli bitter-cli\n",
        names = names.join(" "),
        global = GLOBAL_OPTIONS.join(" "),
    )
}

/// Text inside single quotes of zsh and fish.
fn quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\'', "'\\''")
}

fn zsh() -> String {
    let entries = entries();
    let mut described = String::new();
    let mut cases = String::new();
    for (name, summary, options, words) in &entries {
        // A colon separates the name from its description.
        described.push_str(&format!(
            "    '{name}:{}'\n",
            quoted(summary).replace(':', "\\:")
        ));
        cases.push_str(&format!(
            "    {name}) options=({}); choices=({}) ;;\n",
            options.join(" "),
            words.join(" ")
        ));
    }
    format!(
        "#compdef bitter-cli\n\
         # zsh completion for bitter-cli. Written by `bitter-cli agent completions zsh`.\n\
         local -a commands options choices\n\
         local command i\n\
         commands=(\n{described})\n\
         if (( CURRENT == 2 )); then\n    \
             compadd -- agent --help --version\n    \
             _files\n    \
             return\n\
         fi\n\
         if [[ $words[2] != agent ]]; then\n    \
             _files\n    \
             return\n\
         fi\n\
         for (( i = 3; i < CURRENT; i++ )); do\n    \
             case $words[i] in\n        \
                 --session) (( i++ )) ;;\n        \
                 -*) ;;\n        \
                 *) command=$words[i]; break ;;\n    \
             esac\n\
         done\n\
         if [[ -z $command ]]; then\n    \
             _describe 'command' commands\n    \
             compadd -- {global}\n    \
             return\n\
         fi\n\
         case $command in\n\
         {cases}\
         esac\n\
         if [[ $PREFIX == -* ]]; then\n    \
             compadd -- $options {global}\n\
         elif (( $#choices )); then\n    \
             compadd -- $choices\n\
         else\n    \
             _files\n\
         fi\n",
        global = GLOBAL_OPTIONS.join(" "),
    )
}

fn fish() -> String {
    let entries = entries();
    let names: Vec<&str> = entries.iter().map(|entry| entry.0).collect();
    let mut text = String::from(
        "# fish completion for bitter-cli. Written by `bitter-cli agent completions fish`.\n\
         complete -c bitter-cli -n __fish_use_subcommand -a agent \
         -d 'Drive the browser from scripts and AI agents'\n\
         complete -c bitter-cli -n '__fish_seen_subcommand_from agent' -l json \
         -d 'Print the result as JSON'\n\
         complete -c bitter-cli -n '__fish_seen_subcommand_from agent' -l session -x \
         -d 'Work with the session of this name'\n",
    );
    let none = format!(
        "__fish_seen_subcommand_from agent; and not __fish_seen_subcommand_from {}",
        names.join(" ")
    );
    for (name, summary, _, _) in &entries {
        text.push_str(&format!(
            "complete -c bitter-cli -f -n '{none}' -a {name} -d '{}'\n",
            quoted(summary)
        ));
    }
    for (name, _, options, words) in &entries {
        let seen =
            format!("__fish_seen_subcommand_from agent; and __fish_seen_subcommand_from {name}");
        for option in options {
            text.push_str(&format!(
                "complete -c bitter-cli -n '{seen}' -l {}\n",
                option.trim_start_matches('-')
            ));
        }
        if !words.is_empty() {
            text.push_str(&format!(
                "complete -c bitter-cli -f -n '{seen}' -a '{}'\n",
                words.join(" ")
            ));
        }
    }
    text
}

/// Text for the body of a manual page.
fn roff(text: &str) -> String {
    let text = text.replace('\\', "\\e").replace('-', "\\-");
    text.lines()
        .map(|line| {
            // A line that starts with a dot or a quote is a request.
            if line.starts_with('.') || line.starts_with('\'') {
                format!("\\&{line}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The manual page `bitter-cli(1)`.
pub fn man_page() -> String {
    let mut page = String::from(
        ".\\\" Written by `bitter-cli agent man`. Do not edit.\n\
         .TH BITTER\\-CLI 1 \"\" \"Bitter Browser\" \"User Commands\"\n\
         .SH NAME\n\
         bitter\\-cli \\- open Bitter Browser, and drive it from scripts and AI agents\n\
         .SH SYNOPSIS\n\
         .B bitter\\-cli\n\
         [\\fIURL\\fR...]\n\
         .br\n\
         .B bitter\\-cli agent\n\
         [\\fB\\-\\-session\\fR \\fINAME\\fR | \\fB\\-\\-attached\\fR] \\fICOMMAND\\fR [\\fIARGUMENTS\\fR] \
         [\\fB\\-\\-json\\fR]\n\
         .SH DESCRIPTION\n\
         Without \\fBagent\\fR, \\fBbitter\\-cli\\fR opens Bitter Browser, with the addresses \
         given.\n\
         .PP\n\
         \\fBbitter\\-cli agent\\fR drives a browser that was started with automation on. That \
         browser uses a separate profile named Agent, kept apart from your own profiles; your \
         own profile is used only when you grant it. A command connects to the running \
         browser through a socket in the control directory. Only \\fBstart\\fR, \\fBfetch\\fR \
         and \\fBmcp\\fR start a browser when none runs.\n\
         .SH COMMANDS\n\
         .SS The browser\n",
    );
    let item = |page: &mut String, usage: &str, summary: &str| {
        page.push_str(&format!(
            ".TP\n\\fB{}\\fR\n{}\n",
            roff(usage),
            roff(summary)
        ));
    };
    for command in COMMANDS {
        item(&mut page, command.usage, command.summary);
    }
    for group in Group::ALL {
        page.push_str(&format!(".SS Tools of the group {}\n", group.name()));
        for tool in TOOLS.iter().filter(|tool| tool.group == group) {
            item(&mut page, &tool.usage(), tool.summary);
        }
    }
    page.push_str(
        ".SH OPTIONS\n\
         .TP\n\
         \\fB\\-\\-json\\fR\n\
         Print the result as JSON, and an error as a JSON object with its kind and message.\n\
         .TP\n\
         \\fB\\-\\-session\\fR \\fINAME\\fR\n\
         Work with the session of this name: a browser of its own, with its own profile, \
         beside the others. A name has 1 to 32 letters, digits, \\- and _.\n\
         .TP\n\
         \\fB\\-\\-attached\\fR\n\
         Work with the browser window whose person allowed it after \\fBattach\\fR: their \
         own window, with the profile that is open in it.\n\
         .TP\n\
         \\fB\\-o\\fR, \\fB\\-\\-output\\fR \\fIFILE\\fR\n\
         Where \\fBscreenshot\\fR, \\fBpdf\\fR, \\fBhar\\fR, \\fBbody\\fR and \\fBtrace stop\\fR \
         write.\n\
         .SH EXIT STATUS\n\
         .TP\n\
         0\n\
         The command was carried out.\n\
         .TP\n\
         1\n\
         The browser refused the command or failed.\n\
         .TP\n\
         2\n\
         The command line was wrong.\n\
         .TP\n\
         3\n\
         No browser could be reached.\n\
         .SH ENVIRONMENT\n\
         .TP\n\
         \\fBBITTER_AGENT_DIR\\fR\n\
         The control directory, instead of \\fIbitter\\-browser\\fR in \
         \\fB$XDG_RUNTIME_DIR\\fR.\n\
         .SH FILES\n\
         .TP\n\
         \\fI$XDG_RUNTIME_DIR/bitter\\-browser/agent.sock\\fR\n\
         The control socket of the default session. The token next to it, \
         \\fIagent.token\\fR, is the key to the browser: both are for their owner only.\n\
         .TP\n\
         \\fI$XDG_RUNTIME_DIR/bitter\\-browser/sessions/NAME/\\fR\n\
         The same for a named session.\n\
         .SH SEE ALSO\n\
         The guide \\fIdocs/agents.md\\fR of Bitter Browser, also at \
         https://browser.bebitterbebetter.com.br.\n",
    );
    page
}

/// A cell of a Markdown table.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// The reference of the tools, in Markdown.
pub fn reference() -> String {
    let mut text = String::from(
        "# Automation tools\n\n\
         <!-- Written by `bitter-cli agent reference`. Do not edit: change \
         `crates/bitter-agent/src/tools.rs` and run \
         `BITTER_UPDATE_DOCS=1 cargo test -p bitter-agent generated_files`. -->\n\n\
         Every tool of [automation](agents.md), as the command line, the MCP server and the \
         control protocol name it. The guide explains how they work together.\n",
    );
    for group in Group::ALL {
        text.push_str(&format!("\n## Group `{}`\n", group.name()));
        for tool in TOOLS.iter().filter(|tool| tool.group == group) {
            text.push_str(&format!(
                "\n### {}\n\n{}\n\n- Command line: `bitter-cli agent {}`\n- MCP tool: `{}`\n\
                 - Protocol method: `{}`\n",
                tool.title,
                tool.summary,
                tool.usage(),
                tool.mcp_name(),
                tool.method
            ));
            if tool.page_content {
                text.push_str(
                    "- The result holds text of the web page. The MCP server marks it as data.\n",
                );
            }
            let schema = tool.input_schema();
            let required: Vec<&str> = schema["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .collect();
            let Some(properties) = schema["properties"]
                .as_object()
                .filter(|map| !map.is_empty())
            else {
                text.push_str("\nIt takes no parameters.\n");
                continue;
            };
            text.push_str(
                "\n| Parameter | Type | Required | What it is |\n| --- | --- | --- | --- |\n",
            );
            // In the order of the tool's own list, not of the schema's keys.
            for param in tool.params {
                let Some(property) = properties.get(param.name) else {
                    continue;
                };
                let mut kind = property["type"].as_str().unwrap_or("string").to_owned();
                if let Some(items) = property["items"]["type"].as_str() {
                    kind = format!("{kind} of {items}");
                } else if let Some(choices) = property["items"]["anyOf"].as_array() {
                    let names: Vec<&str> = choices
                        .iter()
                        .filter_map(|choice| choice["type"].as_str())
                        .collect();
                    kind = format!("{kind} of {}", names.join(" or "));
                }
                if let (Some(low), Some(high)) =
                    (property["minimum"].as_i64(), property["maximum"].as_u64())
                {
                    kind = format!("{kind}, {low} to {high}");
                }
                if let Some(choices) = property["enum"].as_array() {
                    let choices: Vec<&str> = choices
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .collect();
                    kind = format!("one of {}", choices.join(", "));
                }
                text.push_str(&format!(
                    "| `{}` | {} | {} | {} |\n",
                    param.name,
                    cell(&kind),
                    if required.contains(&param.name) {
                        "yes"
                    } else {
                        "no"
                    },
                    cell(param.help)
                ));
            }
        }
    }
    text
}

/// The files written from this module, as paths from the repository
/// root, with their content.
pub fn generated_files() -> Vec<(&'static str, String)> {
    vec![
        ("crates/bitter-agent/data/bitter-cli.bash", bash()),
        ("crates/bitter-agent/data/_bitter-cli", zsh()),
        ("crates/bitter-agent/data/bitter-cli.fish", fish()),
        ("crates/bitter-agent/data/bitter-cli.1", man_page()),
        ("docs/agent-tools.md", reference()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn generated_files_are_up_to_date() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let update = std::env::var_os("BITTER_UPDATE_DOCS").is_some();
        for (path, content) in generated_files() {
            let file = root.join(path);
            if update {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, &content).unwrap();
            }
            let kept = std::fs::read_to_string(&file).unwrap_or_default();
            assert!(
                kept == content,
                "{path} is out of date. Run \
                 `BITTER_UPDATE_DOCS=1 cargo test -p bitter-agent generated_files`."
            );
        }
    }

    #[test]
    fn completions_name_every_command_and_option() {
        assert_eq!(completions("powershell"), None);
        for shell in SHELLS {
            let script = completions(shell).unwrap();
            for command in COMMANDS {
                assert!(script.contains(command.name), "{shell}: {}", command.name);
            }
            for tool in TOOLS {
                assert!(script.contains(tool.name), "{shell}: {}", tool.name);
            }
            for word in [
                "agent",
                "session",
                "headless",
                "max-chars",
                "full-page",
                "save",
            ] {
                assert!(script.contains(word), "{shell}: {word}");
            }
        }
        // Commands and tools have different names.
        let mut names: Vec<&str> = entries().iter().map(|entry| entry.0).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        assert_eq!(quoted("it's a \\ path"), "it'\\''s a \\\\ path");
    }

    #[test]
    fn the_manual_page_and_the_reference_cover_every_tool() {
        let page = man_page();
        assert!(page.starts_with(".\\\" Written by"));
        assert!(page.contains(".SH EXIT STATUS"));
        let reference = reference();
        for tool in TOOLS {
            assert!(page.contains(&roff(&tool.usage())), "{}", tool.name);
            assert!(
                reference.contains(&format!("`{}`", tool.mcp_name())),
                "{}",
                tool.name
            );
        }
        assert!(reference.contains("| `max_chars` | integer, 1 to 2000000 | no |"));
        assert!(reference.contains("It takes no parameters."));
        assert_eq!(roff(".x\n'y\na-b\\c"), "\\&.x\n\\&'y\na\\-b\\ec");
        assert_eq!(cell("a|b\nc"), "a\\|b c");
    }
}
