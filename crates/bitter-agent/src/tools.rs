//! The tools an automation client has: one list for the command line and
//! for the MCP server, so both offer the same things with the same words.

use crate::protocol::{DEFAULT_MAX_CHARS, DEFAULT_TIMEOUT_MS, MAX_CHARS, MAX_TIMEOUT_MS};
use serde_json::{Map, Value, json};

/// What a tool does to the browser. An MCP server can offer some groups
/// only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Reads tabs and pages without changing them.
    Read,
    /// Opens, closes and selects tabs and loads addresses.
    Navigate,
    /// Clicks, types and selects in the page.
    Input,
    /// Runs a script in the page.
    Script,
}

impl Group {
    pub const ALL: [Self; 4] = [Self::Read, Self::Navigate, Self::Input, Self::Script];

    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Navigate => "navigate",
            Self::Input => "input",
            Self::Script => "script",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.name() == name)
    }
}

/// The type of a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// A whole number from 1 to the limit.
    Number(u64),
    Flag,
}

/// One parameter of a tool.
#[derive(Debug)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    /// On the command line, given by position instead of by name.
    pub positional: bool,
    pub help: &'static str,
    pub choices: &'static [&'static str],
}

const fn text(name: &'static str, required: bool, positional: bool, help: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Text,
        required,
        positional,
        help,
        choices: &[],
    }
}

const TAB: Param = text(
    "tab",
    false,
    false,
    "The id of the tab, from `tabs`. Without it, the tab on screen.",
);
const TIMEOUT: Param = Param {
    name: "timeout_ms",
    kind: Kind::Number(MAX_TIMEOUT_MS),
    required: false,
    positional: false,
    help: "How long to wait, in milliseconds. The default is 30000.",
    choices: &[],
};
const MAX: Param = Param {
    name: "max_chars",
    kind: Kind::Number(MAX_CHARS as u64),
    required: false,
    positional: false,
    help: "The most characters to return. The default is 100000.",
    choices: &[],
};
const TARGET: Param = text(
    "target",
    true,
    true,
    "The element: a reference from the last snapshot, such as e12, or a CSS selector.",
);
const URL: Param = text(
    "url",
    true,
    true,
    "The address, starting with https:// or http://.",
);

/// One tool.
#[derive(Debug)]
pub struct Tool {
    /// The command line name, such as `select-option`.
    pub name: &'static str,
    /// The method of the control protocol.
    pub method: &'static str,
    pub group: Group,
    pub title: &'static str,
    pub summary: &'static str,
    pub params: &'static [Param],
    /// Whether the result holds text that comes from the web page.
    pub page_content: bool,
}

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "tabs",
        method: "tabs.list",
        group: Group::Read,
        title: "List tabs",
        summary: "List the open tabs with their ids, titles and addresses.",
        params: &[],
        page_content: true,
    },
    Tool {
        name: "open",
        method: "tabs.open",
        group: Group::Navigate,
        title: "Open a tab",
        summary: "Open an address in a new tab and wait until it has loaded.",
        params: &[
            URL,
            Param {
                name: "background",
                kind: Kind::Flag,
                required: false,
                positional: false,
                help: "Keep the tab on screen where it is.",
                choices: &[],
            },
            TIMEOUT,
        ],
        page_content: true,
    },
    Tool {
        name: "select",
        method: "tabs.select",
        group: Group::Navigate,
        title: "Select a tab",
        summary: "Put a tab on screen.",
        params: &[text("tab", true, true, "The id of the tab, from `tabs`.")],
        page_content: false,
    },
    Tool {
        name: "close",
        method: "tabs.close",
        group: Group::Navigate,
        title: "Close a tab",
        summary: "Close a tab.",
        params: &[text("tab", true, true, "The id of the tab, from `tabs`.")],
        page_content: false,
    },
    Tool {
        name: "goto",
        method: "page.navigate",
        group: Group::Navigate,
        title: "Go to an address",
        summary: "Load an address in a tab and wait until it has loaded.",
        params: &[URL, TAB, TIMEOUT],
        page_content: true,
    },
    Tool {
        name: "back",
        method: "page.back",
        group: Group::Navigate,
        title: "Go back",
        summary: "Go back one page in the tab's history.",
        params: &[TAB, TIMEOUT],
        page_content: true,
    },
    Tool {
        name: "forward",
        method: "page.forward",
        group: Group::Navigate,
        title: "Go forward",
        summary: "Go forward one page in the tab's history.",
        params: &[TAB, TIMEOUT],
        page_content: true,
    },
    Tool {
        name: "reload",
        method: "page.reload",
        group: Group::Navigate,
        title: "Reload",
        summary: "Load the page again.",
        params: &[TAB, TIMEOUT],
        page_content: true,
    },
    Tool {
        name: "wait",
        method: "page.wait",
        group: Group::Read,
        title: "Wait",
        summary: "Wait until an element matches a selector, the page shows a text, \
                  or (with neither) the page has loaded.",
        params: &[
            text(
                "selector",
                false,
                false,
                "A CSS selector that must match an element.",
            ),
            text("text", false, false, "A text the page must show."),
            TAB,
            TIMEOUT,
        ],
        page_content: false,
    },
    Tool {
        name: "snapshot",
        method: "page.snapshot",
        group: Group::Read,
        title: "Page snapshot",
        summary: "Describe the page as a tree of headings, text, links and form fields. \
                  Elements that can be used carry a reference such as [ref=e12] for \
                  `click`, `fill`, `select-option` and `press`.",
        params: &[TAB, MAX],
        page_content: true,
    },
    Tool {
        name: "read",
        method: "page.read",
        group: Group::Read,
        title: "Read the page",
        summary: "Return the page's content as Markdown, plain text or HTML.",
        params: &[
            Param {
                name: "format",
                kind: Kind::Text,
                required: false,
                positional: false,
                help: "markdown (the default), text or html.",
                choices: &["markdown", "text", "html"],
            },
            TAB,
            MAX,
        ],
        page_content: true,
    },
    Tool {
        name: "eval",
        method: "page.evaluate",
        group: Group::Script,
        title: "Run a script",
        summary: "Run JavaScript in the page and return its value as JSON. The script \
                  is an expression or a function, which may be async.",
        params: &[
            text(
                "script",
                true,
                true,
                "An expression such as `document.title`, or a function such as `() => location.href`.",
            ),
            TAB,
            TIMEOUT,
        ],
        page_content: true,
    },
    Tool {
        name: "click",
        method: "page.click",
        group: Group::Input,
        title: "Click",
        summary: "Click an element.",
        params: &[TARGET, TAB],
        page_content: false,
    },
    Tool {
        name: "fill",
        method: "page.fill",
        group: Group::Input,
        title: "Fill a field",
        summary: "Replace the text of an input, a text area or an editable element.",
        params: &[TARGET, text("value", true, true, "The new text."), TAB],
        page_content: false,
    },
    Tool {
        name: "select-option",
        method: "page.select_option",
        group: Group::Input,
        title: "Select an option",
        summary: "Choose an option of a drop-down list by its value or its label.",
        params: &[
            TARGET,
            text("value", true, true, "The option's value or label."),
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "press",
        method: "page.press",
        group: Group::Input,
        title: "Press a key",
        summary: "Press a key, such as Enter, Tab, Escape, ArrowDown or a character, \
                  on an element or on the element that has the focus.",
        params: &[
            text(
                "key",
                true,
                true,
                "The key's name, as in KeyboardEvent.key.",
            ),
            text(
                "target",
                false,
                false,
                "The element to press the key on. Without it, the element with the focus.",
            ),
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "screenshot",
        method: "page.screenshot",
        group: Group::Read,
        title: "Screenshot",
        summary: "Take a PNG picture of the page.",
        params: &[
            Param {
                name: "full_page",
                kind: Kind::Flag,
                required: false,
                positional: false,
                help: "The whole page instead of the part on screen.",
                choices: &[],
            },
            TAB,
        ],
        page_content: false,
    },
];

/// The tool with this command line name.
pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

impl Param {
    /// The option on the command line, such as `--timeout-ms`.
    pub fn option(&self) -> String {
        format!("--{}", self.name.replace('_', "-"))
    }
}

impl Tool {
    /// The tool's name for MCP clients, such as `browser_select_option`.
    pub fn mcp_name(&self) -> String {
        format!("browser_{}", self.name.replace('-', "_"))
    }

    /// The JSON Schema of the tool's arguments.
    pub fn input_schema(&self) -> Value {
        let mut properties = Map::new();
        for param in self.params {
            let mut schema = match param.kind {
                Kind::Text => json!({ "type": "string" }),
                Kind::Number(max) => json!({ "type": "integer", "minimum": 1, "maximum": max }),
                Kind::Flag => json!({ "type": "boolean" }),
            };
            schema["description"] = json!(param.help);
            if !param.choices.is_empty() {
                schema["enum"] = json!(param.choices);
            }
            properties.insert(param.name.to_owned(), schema);
        }
        let required: Vec<&str> = self
            .params
            .iter()
            .filter(|param| param.required)
            .map(|param| param.name)
            .collect();
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
    }

    /// One line that shows how to call the tool from the command line.
    pub fn usage(&self) -> String {
        let mut usage = self.name.to_owned();
        for param in self.params.iter().filter(|param| param.positional) {
            usage.push_str(&format!(" {}", param.name.to_uppercase()));
        }
        for param in self.params.iter().filter(|param| !param.positional) {
            match param.kind {
                Kind::Flag => usage.push_str(&format!(" [{}]", param.option())),
                _ => usage.push_str(&format!(
                    " [{} {}]",
                    param.option(),
                    param.name.to_uppercase()
                )),
            }
        }
        usage
    }

    /// Turns command line words into the tool's arguments.
    pub fn arguments(&self, words: &[String]) -> Result<Value, String> {
        let mut arguments = Map::new();
        let mut positional = self.params.iter().filter(|param| param.positional);
        let mut words = words.iter();
        let mut options_ended = false;
        while let Some(word) = words.next() {
            if !options_ended && word == "--" {
                options_ended = true;
                continue;
            }
            if !options_ended && word.starts_with("--") {
                let (option, inline) = match word.split_once('=') {
                    Some((option, value)) => (option, Some(value.to_owned())),
                    None => (word.as_str(), None),
                };
                let param = self
                    .params
                    .iter()
                    .find(|param| param.option() == option)
                    .ok_or_else(|| format!("`{}` has no option {option}.", self.name))?;
                let value = match (param.kind, inline) {
                    (Kind::Flag, None) => Value::Bool(true),
                    (Kind::Flag, Some(_)) => {
                        return Err(format!("{option} takes no value."));
                    }
                    (_, Some(value)) => self.value(param, &value)?,
                    (_, None) => {
                        let value = words
                            .next()
                            .ok_or_else(|| format!("{option} needs a value."))?;
                        self.value(param, value)?
                    }
                };
                arguments.insert(param.name.to_owned(), value);
                continue;
            }
            let param = positional
                .next()
                .ok_or_else(|| format!("`{}` does not take “{word}”.", self.name))?;
            arguments.insert(param.name.to_owned(), self.value(param, word)?);
        }
        for param in self.params.iter().filter(|param| param.required) {
            if !arguments.contains_key(param.name) {
                return Err(format!(
                    "`{}` needs {}. Usage: {}",
                    self.name,
                    param.name.to_uppercase(),
                    self.usage()
                ));
            }
        }
        Ok(Value::Object(arguments))
    }

    fn value(&self, param: &Param, word: &str) -> Result<Value, String> {
        match param.kind {
            Kind::Number(max) => word
                .parse::<u64>()
                .ok()
                .filter(|number| (1..=max).contains(number))
                .map(Value::from)
                .ok_or_else(|| {
                    format!("{} must be a whole number from 1 to {max}.", param.option())
                }),
            _ if !param.choices.is_empty() && !param.choices.contains(&word) => Err(format!(
                "{} must be one of: {}.",
                param.option(),
                param.choices.join(", ")
            )),
            _ => Ok(Value::from(word)),
        }
    }
}

/// A result as text for a person or a language model.
pub fn render(result: &Value) -> String {
    let field = |name: &str| result.get(name).and_then(Value::as_str);
    if let Some(tabs) = result.get("tabs").and_then(Value::as_array) {
        if tabs.is_empty() {
            return "No tabs are open.".to_owned();
        }
        return tabs
            .iter()
            .map(|tab| {
                let text = |name: &str| tab.get(name).and_then(Value::as_str).unwrap_or("");
                format!(
                    "{} {}  {}  {}",
                    if tab["active"] == true { "*" } else { " " },
                    text("id"),
                    text("title"),
                    text("url"),
                )
                .trim_end()
                .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    if let Some(content) = field("snapshot").or_else(|| field("content")) {
        let mut text = content.to_owned();
        if result["truncated"] == true {
            text.push_str("\n[The page is longer. Ask for more with a larger max_chars.]");
        }
        return text;
    }
    if let Some(value) = result.get("value") {
        return serde_json::to_string_pretty(value).unwrap_or_default();
    }
    if let Some(message) = field("message") {
        return message.to_owned();
    }
    if let Some(url) = field("url") {
        let tab = field("tab")
            .map(|tab| format!("{tab}  "))
            .unwrap_or_default();
        return format!("{tab}{}  {url}", field("title").unwrap_or(""));
    }
    serde_json::to_string_pretty(result).unwrap_or_default()
}

/// The defaults, so the documentation and the schema say the same.
pub const DEFAULTS: (u64, usize) = (DEFAULT_TIMEOUT_MS, DEFAULT_MAX_CHARS);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Call;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn every_tool_has_a_unique_name_and_a_method_the_browser_knows() {
        let mut names: Vec<&str> = TOOLS.iter().map(|tool| tool.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), TOOLS.len());
        for tool in TOOLS {
            assert_eq!(find(tool.name).map(|found| found.method), Some(tool.method));
            assert!(tool.mcp_name().starts_with("browser_"));
            assert!(!tool.mcp_name().contains('-'));
            assert!(tool.summary.ends_with('.'), "{}", tool.name);
            assert!(!tool.title.is_empty());
            // The browser knows the method: with no parameters it asks
            // for one, or accepts the call.
            match Call::parse(tool.method, &json!({})) {
                Ok(_) => {}
                Err(error) => assert_ne!(
                    error.kind,
                    crate::protocol::ErrorKind::UnknownMethod,
                    "{}",
                    tool.method
                ),
            }
        }
        assert_eq!(find("fly").map(|tool| tool.name), None);
        assert_eq!(DEFAULTS, (30_000, 100_000));
    }

    #[test]
    fn groups_have_names() {
        for group in Group::ALL {
            assert_eq!(Group::parse(group.name()), Some(group));
        }
        assert_eq!(Group::parse("all"), None);
    }

    #[test]
    fn schemas_list_the_parameters_and_the_required_ones() {
        let schema = find("read").unwrap().input_schema();
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["required"], json!([]));
        assert_eq!(
            schema["properties"]["format"]["enum"],
            json!(["markdown", "text", "html"])
        );
        assert_eq!(schema["properties"]["max_chars"]["type"], "integer");
        assert_eq!(schema["properties"]["max_chars"]["maximum"], 2_000_000);
        assert_eq!(schema["additionalProperties"], false);
        let schema = find("fill").unwrap().input_schema();
        assert_eq!(schema["required"], json!(["target", "value"]));
        let schema = find("screenshot").unwrap().input_schema();
        assert_eq!(schema["properties"]["full_page"]["type"], "boolean");
    }

    #[test]
    fn command_line_words_become_arguments() {
        let arguments = |tool: &str, text: &str| find(tool).unwrap().arguments(&words(text));
        assert_eq!(arguments("tabs", ""), Ok(json!({})));
        assert_eq!(
            arguments("open", "https://a.example --background --timeout-ms 500"),
            Ok(json!({ "url": "https://a.example", "background": true, "timeout_ms": 500 }))
        );
        assert_eq!(
            arguments("goto", "--tab=t2 https://a.example"),
            Ok(json!({ "url": "https://a.example", "tab": "t2" }))
        );
        assert_eq!(
            arguments("fill", "e3 hello --tab t1"),
            Ok(json!({ "target": "e3", "value": "hello", "tab": "t1" }))
        );
        // After `--`, words that start with dashes are values.
        assert_eq!(
            arguments("fill", "e3 -- --not-an-option"),
            Ok(json!({ "target": "e3", "value": "--not-an-option" }))
        );
        assert_eq!(
            arguments("read", "--format text --max-chars 20"),
            Ok(json!({ "format": "text", "max_chars": 20 }))
        );
        assert_eq!(
            arguments("screenshot", "--full-page"),
            Ok(json!({ "full_page": true }))
        );
    }

    #[test]
    fn wrong_command_lines_say_what_is_wrong() {
        let error = |tool: &str, text: &str| {
            find(tool)
                .unwrap()
                .arguments(&words(text))
                .expect_err("refused")
        };
        assert!(error("goto", "").contains("needs URL. Usage: goto URL [--tab TAB]"));
        assert!(error("tabs", "extra").contains("does not take “extra”"));
        assert!(error("tabs", "--loud").contains("no option --loud"));
        assert!(error("goto", "https://a.example --timeout-ms").contains("needs a value"));
        assert!(error("goto", "https://a.example --timeout-ms soon").contains("whole number"));
        assert!(error("goto", "https://a.example --timeout-ms 0").contains("from 1 to 300000"));
        assert!(error("read", "--format pdf").contains("one of: markdown, text, html"));
        assert!(error("screenshot", "--full-page=yes").contains("takes no value"));
        assert_eq!(
            find("press").unwrap().usage(),
            "press KEY [--target TARGET] [--tab TAB]"
        );
    }

    #[test]
    fn results_read_well_as_text() {
        assert_eq!(render(&json!({ "tabs": [] })), "No tabs are open.");
        assert_eq!(
            render(&json!({ "tabs": [
                { "id": "t1", "title": "One", "url": "https://one.example/", "active": true },
                { "id": "t2", "title": "", "url": "about:blank", "active": false },
            ] })),
            "* t1  One  https://one.example/\n  t2    about:blank"
        );
        assert_eq!(
            render(&json!({ "snapshot": "- heading \"A\"", "truncated": false })),
            "- heading \"A\""
        );
        assert!(
            render(&json!({ "content": "# A", "truncated": true })).ends_with("larger max_chars.]")
        );
        assert_eq!(render(&json!({ "value": { "a": 1 } })), "{\n  \"a\": 1\n}");
        assert_eq!(render(&json!({ "value": null })), "null");
        assert_eq!(render(&json!({ "message": "Clicked." })), "Clicked.");
        assert_eq!(
            render(&json!({ "tab": "t1", "title": "One", "url": "https://one.example/" })),
            "t1  One  https://one.example/"
        );
        assert_eq!(
            render(&json!({ "url": "https://one.example/" })),
            "  https://one.example/"
        );
        assert_eq!(render(&json!({ "width": 2 })), "{\n  \"width\": 2\n}");
    }
}
