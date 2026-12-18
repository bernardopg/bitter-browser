//! The tools an automation client has: one list for the command line and
//! for the MCP server, so both offer the same things with the same words.

use crate::protocol::{
    DEFAULT_MAX_CHARS, DEFAULT_TIMEOUT_MS, MAX_CHARS, MAX_KBPS, MAX_LATENCY_MS, MAX_OFFSET,
    MAX_SCROLL, MAX_TIMEOUT_MS, MAX_VIEWPORT,
};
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
    /// Changes what the network gives pages, and reads and writes cookies.
    Network,
}

impl Group {
    pub const ALL: [Self; 5] = [
        Self::Read,
        Self::Navigate,
        Self::Input,
        Self::Script,
        Self::Network,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Navigate => "navigate",
            Self::Input => "input",
            Self::Script => "script",
            Self::Network => "network",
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
    /// A whole number from minus the limit to the limit.
    Signed(i64),
    /// A whole number from 0 to the limit.
    Amount(u64),
    /// `on` or `off` on the command line, true or false in the protocol.
    Switch,
    /// Several texts: every word given by position.
    List,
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

const fn flag(name: &'static str, help: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Flag,
        required: false,
        positional: false,
        help,
        choices: &[],
    }
}

const fn number(name: &'static str, kind: Kind, help: &'static str) -> Param {
    Param {
        name,
        kind,
        required: false,
        positional: false,
        help,
        choices: &[],
    }
}

const WORKSPACE: Param = Param {
    name: "workspace",
    kind: Kind::Text,
    required: false,
    positional: false,
    help: "The workspace: main, second, third, fourth or fifth. Without it, the one on screen.",
    choices: &["main", "second", "third", "fourth", "fifth"],
};

const fn switch(name: &'static str, help: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Switch,
        required: false,
        positional: false,
        help,
        choices: &[],
    }
}

const CLEAR: Param = flag("clear", "Forget the entries after listing them.");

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
const OFFSET: Param = Param {
    name: "offset",
    kind: Kind::Amount(MAX_OFFSET as u64),
    required: false,
    positional: false,
    help: "Where to go on from in a long page: the next_offset of the answer before.",
    choices: &[],
};
const TARGET: Param = text(
    "target",
    true,
    true,
    "The element: a reference from the last snapshot, such as e12, a CSS selector, \
     text=NAME for the link, button or field of that name, or a place as x,y.",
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
            WORKSPACE,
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
        // Not `stop`: on the command line that closes the browser.
        name: "stop-loading",
        method: "page.stop",
        group: Group::Navigate,
        title: "Stop loading",
        summary: "Stop the load of a page.",
        params: &[TAB],
        page_content: false,
    },
    Tool {
        name: "workspace",
        method: "browser.workspace",
        group: Group::Navigate,
        title: "Show a workspace",
        summary: "Show a workspace. Without a name, say which one is \
                  on screen and how many tabs each has.",
        params: &[Param {
            name: "workspace",
            kind: Kind::Text,
            required: false,
            positional: true,
            help: "main, second, third, fourth or fifth.",
            choices: &["main", "second", "third", "fourth", "fifth"],
        }],
        page_content: false,
    },
    Tool {
        name: "downloads",
        method: "browser.downloads",
        group: Group::Read,
        title: "Downloads",
        summary: "List the downloads with their file, source and state.",
        params: &[
            flag("cancel", "Stop the downloads that are under way first."),
            text(
                "to",
                false,
                false,
                "Save the next downloads to this directory instead of the download directory \
                 (needs the grant files); an empty text ends that.",
            ),
        ],
        page_content: true,
    },
    Tool {
        name: "wait",
        method: "page.wait",
        group: Group::Read,
        title: "Wait",
        summary: "Wait until an element matches a selector, the page shows a text, a \
                  script returns a true value, the network is idle, or (with none of them) the \
                  page has loaded. Selectors and texts are looked for in the frames too, also \
                  those of other sites, and the result names the frame that matched.",
        params: &[
            text(
                "selector",
                false,
                false,
                "A CSS selector that must match an element.",
            ),
            text("text", false, false, "A text the page must show."),
            text(
                "script",
                false,
                false,
                "An expression or a function that must return a true value.",
            ),
            flag(
                "network_idle",
                "Wait until the page has loaded and no request has been under way for half a second.",
            ),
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
        params: &[TAB, MAX, OFFSET],
        page_content: true,
    },
    Tool {
        name: "extract",
        method: "page.extract",
        group: Group::Read,
        title: "Extract values",
        summary: "Read named values from the page into the shape of a JSON schema. \
                  A property says where its value is with `selector` (CSS) and, for \
                  something other than the text, `attribute`; an array takes one item \
                  per element its `selector` matches, and its items look inside that \
                  element. Without a selector, a property is looked for by name in the \
                  page's structured data, `itemprop` attributes and meta tags. Values \
                  are converted to the schema's types; what is not found is null.",
        params: &[
            text(
                "schema",
                true,
                true,
                "The JSON schema, as text: an object with `properties`.",
            ),
            TAB,
        ],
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
            flag(
                "main",
                "Only the main content: without navigation, sidebars, banners and footers.",
            ),
            TAB,
            MAX,
            OFFSET,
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
            flag(
                "isolated",
                "Run apart from the page's own scripts: the document is shared, the JavaScript objects are not.",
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
        params: &[
            TARGET,
            flag("double", "Click twice, as a double click."),
            TAB,
        ],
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
        summary: "Take a picture of the page, of the whole document or of one element.",
        params: &[
            Param {
                name: "full_page",
                kind: Kind::Flag,
                required: false,
                positional: false,
                help: "The whole page instead of the part on screen.",
                choices: &[],
            },
            text(
                "target",
                false,
                false,
                "Only this element: a reference, a selector or a place.",
            ),
            Param {
                name: "format",
                kind: Kind::Text,
                required: false,
                positional: false,
                help: "png (the default), jpeg or webp.",
                choices: &["png", "jpeg", "webp"],
            },
            number(
                "quality",
                Kind::Number(100),
                "From 1 to 100, for jpeg and webp. The default is 85.",
            ),
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "type",
        method: "page.type",
        group: Group::Input,
        title: "Type text",
        summary: "Type text key by key into an element, or where the focus is. Unlike \
                  `fill`, it keeps what the field holds and the page sees each key.",
        params: &[
            text("text", true, true, "The text to type."),
            text(
                "target",
                false,
                false,
                "The element to type into. Without it, the element with the focus.",
            ),
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "drag",
        method: "page.drag",
        group: Group::Input,
        title: "Drag",
        summary: "Press the pointer on one element or place, move it to another and \
                  release it.",
        params: &[
            text(
                "from",
                true,
                true,
                "Where the drag starts: a reference, a selector or x,y.",
            ),
            text(
                "to",
                true,
                true,
                "Where it ends: a reference, a selector or x,y.",
            ),
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "fill-form",
        method: "page.fill_form",
        group: Group::Input,
        title: "Fill a form",
        summary: "Fill several fields in one call. Give a target and its value for each \
                  field: text for a text field, an option for a list, true or false for a \
                  check box.",
        params: &[
            Param {
                name: "fields",
                kind: Kind::List,
                required: true,
                positional: true,
                help: "Pairs: a target, then its value, for each field. MCP clients may \
                       also give objects: {\"target\": \"#name\", \"value\": \"Ada\"}.",
                choices: &[],
            },
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "upload",
        method: "page.upload",
        group: Group::Input,
        title: "Upload files",
        summary: "Give files to a file field. The files must be in the upload folder the \
                  browser was started with.",
        params: &[
            TARGET,
            Param {
                name: "files",
                kind: Kind::List,
                required: true,
                positional: true,
                help: "Paths of files in the upload folder.",
                choices: &[],
            },
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "hover",
        method: "page.hover",
        group: Group::Input,
        title: "Hover",
        summary: "Move the pointer over an element, as far as the page's scripts can tell.",
        params: &[TARGET, TAB],
        page_content: false,
    },
    Tool {
        name: "scroll",
        method: "page.scroll",
        group: Group::Input,
        title: "Scroll",
        summary: "Bring an element into view, or scroll the page (or the element) by a \
                  number of pixels.",
        params: &[
            text(
                "target",
                false,
                false,
                "The element to bring into view, or to scroll when --dx or --dy is given.",
            ),
            number(
                "dx",
                Kind::Signed(MAX_SCROLL),
                "Pixels to the right; negative to the left.",
            ),
            number("dy", Kind::Signed(MAX_SCROLL), "Pixels down; negative up."),
            TAB,
        ],
        page_content: false,
    },
    Tool {
        name: "pdf",
        method: "page.pdf",
        group: Group::Read,
        title: "Save as PDF",
        summary: "Print the page to a PDF file.",
        params: &[TAB],
        page_content: false,
    },
    Tool {
        name: "console",
        method: "page.console",
        group: Group::Read,
        title: "Console messages",
        summary: "List what the page wrote to its console and the errors its scripts did \
                  not catch, since the tab came under automation.",
        params: &[CLEAR, TAB],
        page_content: true,
    },
    Tool {
        name: "network",
        method: "page.network",
        group: Group::Read,
        title: "Network requests",
        summary: "List the requests the tab made, with their number, method, status, type, \
                  size and time. The number names a request for `body`.",
        params: &[
            flag(
                "headers",
                "Include the request and response headers, without the values of those that \
                 sign the person in (Cookie, Authorization and the like).",
            ),
            flag(
                "values",
                "With --headers, show those values too. On the command line only.",
            ),
            flag(
                "bodies",
                "Include what the page sent with its own requests (fetch, XMLHttpRequest, \
                 beacons and forms), up to 65536 characters each. Passwords of forms are left out.",
            ),
            flag(
                "timing",
                "Include the time each request spent waiting for a name, a connection, the \
                 first byte and the rest, as the page measured it.",
            ),
            CLEAR,
            TAB,
        ],
        page_content: true,
    },
    Tool {
        name: "body",
        method: "page.body",
        group: Group::Read,
        title: "Response body",
        summary: "Return the body of one response of the network list.",
        params: &[
            Param {
                name: "id",
                kind: Kind::Amount(u64::MAX),
                required: true,
                positional: true,
                help: "The number of the request, from `network`.",
                choices: &[],
            },
            TAB,
        ],
        page_content: true,
    },
    Tool {
        name: "block",
        method: "network.block",
        group: Group::Network,
        title: "Block requests",
        summary: "Do not make requests whose address matches one of the patterns (`*` \
                  stands for any text). The list replaces the one before; without a \
                  pattern nothing is blocked any more.",
        params: &[Param {
            name: "patterns",
            kind: Kind::List,
            required: false,
            positional: true,
            help: "Address patterns such as *.png or https://ads.example/*.",
            choices: &[],
        }],
        page_content: false,
    },
    Tool {
        name: "offline",
        method: "network.offline",
        group: Group::Network,
        title: "Offline mode",
        summary: "Cut pages off from the network, or connect them again.",
        params: &[Param {
            name: "offline",
            kind: Kind::Switch,
            required: true,
            positional: true,
            help: "on to cut the network off, off to connect it again.",
            choices: &[],
        }],
        page_content: false,
    },
    Tool {
        name: "mock",
        method: "network.mock",
        group: Group::Network,
        title: "Mock responses",
        summary: "Answer the page's own requests (fetch and XMLHttpRequest) that match a \
                  pattern with a made-up response, without asking the network. Without a \
                  pattern, list the rules.",
        params: &[
            text(
                "pattern",
                false,
                true,
                "The address pattern, such as */api/user.",
            ),
            number(
                "status",
                Kind::Number(599),
                "The HTTP status. The default is 200.",
            ),
            text(
                "content_type",
                false,
                false,
                "The Content-Type. The default is application/json.",
            ),
            text("body", false, false, "The body of the response."),
            flag("clear", "Remove every rule."),
        ],
        page_content: false,
    },
    Tool {
        name: "redirect",
        method: "network.redirect",
        group: Group::Network,
        title: "Redirect requests",
        summary: "Send the requests that match a pattern to another address instead: a \
                  local copy of a script, a test server in place of the real one. Without \
                  a pattern, list the rules.",
        params: &[
            text(
                "pattern",
                false,
                true,
                "The address pattern, such as https://cdn.example/app.js.",
            ),
            text("to", false, true, "The web address to ask instead."),
            flag("clear", "Remove every rule."),
        ],
        page_content: false,
    },
    Tool {
        name: "rewrite",
        method: "network.rewrite",
        group: Group::Network,
        title: "Rewrite requests",
        summary: "Change the method or the body of the page's own requests to the addresses \
                  that match a pattern: fetch, XMLHttpRequest, beacons and form submissions. \
                  Fields given as name=value are set in a JSON, URL-encoded or form body; \
                  name=null removes one. Without a pattern, list the rules.",
        params: &[
            text(
                "pattern",
                false,
                true,
                "The address pattern, such as https://shop.example/api/*.",
            ),
            Param {
                name: "set",
                kind: Kind::List,
                required: false,
                positional: true,
                help: "Fields to set in the body, as name=value. The value is read as JSON \
                       when it is JSON (3, true, null, [\"a\"]), otherwise as text.",
                choices: &[],
            },
            text(
                "method",
                false,
                false,
                "The method to send instead, such as PUT. A form is sent as GET or POST only.",
            ),
            text(
                "body",
                false,
                false,
                "The body to send instead, in place of the page's.",
            ),
            flag("clear", "Remove every rule."),
        ],
        page_content: false,
    },
    Tool {
        name: "headers",
        method: "network.headers",
        group: Group::Network,
        title: "Extra request headers",
        summary: "Add headers to the navigations you start and to the page's fetch and \
                  XMLHttpRequest calls. The list replaces the one before; without a header, \
                  list them.",
        params: &[
            Param {
                name: "headers",
                kind: Kind::List,
                required: false,
                positional: true,
                help: "Headers written as 'Name: value'.",
                choices: &[],
            },
            flag("clear", "Remove every extra header."),
        ],
        page_content: false,
    },
    Tool {
        name: "throttle",
        method: "network.throttle",
        group: Group::Network,
        title: "Throttle the network",
        summary: "Slow the network down: a delay for each connection and a limit on the \
                  speed. Without options, the network is as fast as it is.",
        params: &[
            number(
                "latency_ms",
                Kind::Amount(MAX_LATENCY_MS),
                "Milliseconds each connection waits before it starts.",
            ),
            number(
                "kbps",
                Kind::Amount(MAX_KBPS),
                "The speed limit in kilobits per second.",
            ),
        ],
        page_content: false,
    },
    Tool {
        name: "cookies",
        method: "cookies.list",
        group: Group::Network,
        title: "List cookies",
        summary: "List the cookies of the automation profile, or those sent to one address, \
                  without their values: a value often signs the person in.",
        params: &[
            text(
                "url",
                false,
                false,
                "Only the cookies sent to this address.",
            ),
            flag(
                "values",
                "Show the values too. On the command line only: the MCP server never gives them.",
            ),
        ],
        page_content: true,
    },
    Tool {
        name: "set-cookie",
        method: "cookies.set",
        group: Group::Network,
        title: "Set a cookie",
        summary: "Store a cookie for the site of an address.",
        params: &[
            URL,
            text("name", true, true, "The cookie's name."),
            text("value", false, true, "The cookie's value."),
            text("path", false, false, "The path. The default is /."),
            flag("secure", "Send it over HTTPS only."),
            flag("http_only", "Hide it from the page's scripts."),
            number(
                "max_age",
                Kind::Amount(400 * 24 * 3600),
                "Seconds to live. Without it, until the browser closes.",
            ),
        ],
        page_content: false,
    },
    Tool {
        name: "delete-cookie",
        method: "cookies.delete",
        group: Group::Network,
        title: "Delete a cookie",
        summary: "Delete the cookies with a name, everywhere or for one address.",
        params: &[
            text("name", true, true, "The cookie's name."),
            text(
                "url",
                false,
                false,
                "Only the cookies sent to this address.",
            ),
        ],
        page_content: false,
    },
    Tool {
        name: "clear-cookies",
        method: "cookies.clear",
        group: Group::Network,
        title: "Clear cookies",
        summary: "Delete every cookie of the automation profile.",
        params: &[],
        page_content: false,
    },
    Tool {
        name: "permissions",
        method: "browser.permissions",
        group: Group::Input,
        title: "Site permissions",
        summary: "List what sites asked permission for (location, camera, microphone, \
                  notifications, clipboard, screen) and how they were answered. With \
                  --allow or --deny, set how the next requests are answered; requests are \
                  denied unless allowed. With --hold on, the next requests wait for you: answer \
                  the oldest with --answer allow or deny. Allowing needs the grant \
                  `permissions`.",
        params: &[
            text(
                "allow",
                false,
                false,
                "Permissions to allow, separated by commas, or all.",
            ),
            text(
                "deny",
                false,
                false,
                "Permissions to deny again, separated by commas, or all.",
            ),
            switch(
                "hold",
                "on: the next requests wait for --answer (60 seconds at most, then the rule \
                 answers); off: the rule answers them at once.",
            ),
            Param {
                name: "answer",
                kind: Kind::Text,
                required: false,
                positional: false,
                help: "Answer the request that waits longest: allow or deny.",
                choices: &["allow", "deny"],
            },
            CLEAR,
        ],
        page_content: true,
    },
    Tool {
        name: "perf",
        method: "page.performance",
        group: Group::Read,
        title: "Page performance",
        summary: "Measure how the page loaded: time to first byte, first and largest \
                  contentful paint, cumulative layout shift with the elements that moved, \
                  long tasks, interaction to next paint, load time, and the slowest and \
                  largest requests. With --reload, load the page again first for a clean \
                  measurement.",
        params: &[
            flag("reload", "Load the page again before measuring."),
            Param {
                name: "record",
                kind: Kind::Text,
                required: false,
                positional: false,
                help: "start records what the page does from now on; stop ends the recording \
                       and reports it: the pauses of the page's thread, the requests and the \
                       nodes added while it ran.",
                choices: &["start", "stop"],
            },
            TAB,
            TIMEOUT,
        ],
        page_content: true,
    },
    Tool {
        name: "memory",
        method: "browser.memory",
        group: Group::Read,
        title: "Memory use",
        summary: "Report the memory of the browser and its web and network processes, and \
                  how many tabs are open and loaded.",
        params: &[],
        page_content: false,
    },
    Tool {
        name: "audit",
        method: "page.audit",
        group: Group::Read,
        title: "Accessibility audit",
        summary: "Check the page for common accessibility problems: images and controls \
                  without a name, a missing language or title, repeated ids and skipped \
                  heading levels. Each problem names an element reference.",
        params: &[TAB],
        page_content: true,
    },
    Tool {
        name: "video",
        method: "page.video",
        group: Group::Read,
        title: "Record a video",
        summary: "Record a video of a tab: `start` begins, and `stop` returns it as a WebM \
                  file (VP8), with what the page showed a number of times a second. On the \
                  command line, `stop` saves it (-o FILE, bitter-video.webm by default).",
        params: &[
            Param {
                name: "action",
                kind: Kind::Text,
                required: true,
                positional: true,
                help: "start or stop.",
                choices: &["start", "stop"],
            },
            Param {
                name: "fps",
                kind: Kind::Number(30),
                required: false,
                positional: false,
                help: "Pictures a second, from 1 to 30. The default is 10.",
                choices: &[],
            },
            TAB,
        ],
        page_content: true,
    },
    Tool {
        name: "trace",
        method: "browser.trace",
        group: Group::Read,
        title: "Record a trace",
        summary: "Record the session: `start` begins, and `stop` returns every call made \
                  since, with its result and a picture of the page after it.",
        params: &[Param {
            name: "action",
            kind: Kind::Text,
            required: true,
            positional: true,
            help: "start or stop.",
            choices: &["start", "stop"],
        }],
        page_content: true,
    },
    Tool {
        name: "dialogs",
        method: "browser.dialogs",
        group: Group::Input,
        title: "Page dialogs",
        summary: "List the alert, confirm and prompt dialogs pages opened and how they were \
                  answered. With --accept or --dismiss, set how the next ones are answered; \
                  without a choice they are dismissed. With --hold on, the next ones wait for \
                  you instead: answer the oldest with --answer accept or dismiss.",
        params: &[
            flag("accept", "Answer the next dialogs with OK."),
            switch(
                "hold",
                "on: the next dialogs wait for --answer (60 seconds at most, then the rule \
                 answers); off: the rule answers them at once.",
            ),
            Param {
                name: "answer",
                kind: Kind::Text,
                required: false,
                positional: false,
                help: "Answer the dialog that waits longest: accept or dismiss. --text is what an \
                       accepted prompt gets.",
                choices: &["accept", "dismiss"],
            },
            flag("dismiss", "Answer the next dialogs with Cancel."),
            text(
                "text",
                false,
                false,
                "What to type in a prompt that is accepted.",
            ),
            CLEAR,
        ],
        page_content: true,
    },
    Tool {
        name: "emulate",
        method: "browser.emulate",
        group: Group::Navigate,
        title: "Emulate a device",
        summary: "Set what pages see of the device: the size of the page area, the user \
                  agent, the color scheme, the pixel ratio, touch, reduced motion, the place \
                  and the languages. Without options, report the current ones.",
        params: &[
            number(
                "width",
                Kind::Number(MAX_VIEWPORT),
                "The width of the page area in pixels.",
            ),
            number(
                "height",
                Kind::Number(MAX_VIEWPORT),
                "The height of the page area in pixels.",
            ),
            text(
                "user_agent",
                false,
                false,
                "The user agent to send. An empty text restores the browser's own.",
            ),
            Param {
                name: "color_scheme",
                kind: Kind::Text,
                required: false,
                positional: false,
                help: "light, dark or system.",
                choices: &["light", "dark", "system"],
            },
            text(
                "scale",
                false,
                false,
                "The device pixel ratio pages are told, from 0.5 to 4.",
            ),
            switch(
                "touch",
                "on to tell pages the device has a touch screen, off to stop.",
            ),
            switch(
                "reduced_motion",
                "on to tell pages the person prefers reduced motion, off to stop.",
            ),
            text(
                "geolocation",
                false,
                false,
                "The place pages are told the device is at, as latitude,longitude, or off.",
            ),
            text(
                "languages",
                false,
                false,
                "The languages pages are told the person prefers, such as pt-BR,en.",
            ),
        ],
        page_content: false,
    },
];

/// The tool with this command line name.
pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

impl Param {
    /// Whether only the command line takes this parameter, not the MCP
    /// server: what a person may ask for and a model should not get.
    pub fn command_line_only(&self) -> bool {
        self.name == "values"
    }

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
        // `dismiss` exists on the command line only: the protocol has
        // `accept` true or false.
        for param in self
            .params
            .iter()
            .filter(|param| param.name != "dismiss" && !param.command_line_only())
        {
            let mut schema = match param.kind {
                // A schema is JSON: an MCP client gives the object itself,
                // the command line its text.
                Kind::Text if param.name == "schema" => json!({ "type": "object" }),
                Kind::Text => json!({ "type": "string" }),
                Kind::Number(max) => json!({ "type": "integer", "minimum": 1, "maximum": max }),
                Kind::Signed(limit) => {
                    json!({ "type": "integer", "minimum": -limit, "maximum": limit })
                }
                Kind::Amount(max) => json!({ "type": "integer", "minimum": 0, "maximum": max }),
                // `fields` also takes the objects other MCP servers send.
                Kind::List if param.name == "fields" => json!({
                    "type": "array",
                    "items": { "anyOf": [
                        { "type": "string" },
                        {
                            "type": "object",
                            "properties": {
                                "target": {
                                    "type": "string",
                                    "description": "A reference, a selector or text=...",
                                },
                                "value": {
                                    "type": ["string", "boolean", "number"],
                                    "description": "The value: text, an option, or true \
                                                    or false for a check box.",
                                },
                            },
                            "required": ["target", "value"],
                        },
                    ] },
                }),
                Kind::List => json!({ "type": "array", "items": { "type": "string" } }),
                Kind::Flag | Kind::Switch => json!({ "type": "boolean" }),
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
            let name = param.name.to_uppercase();
            usage.push_str(&match (param.kind, param.required) {
                (Kind::Switch, _) => " on|off".to_owned(),
                (Kind::List, _) => format!(" [{name}...]"),
                (_, true) => format!(" {name}"),
                (_, false) => format!(" [{name}]"),
            });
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
            // A list takes every word that is left.
            if let Some(list) = self
                .params
                .iter()
                .find(|param| param.positional && param.kind == Kind::List)
                && arguments.contains_key(list.name)
            {
                if let Some(Value::Array(items)) = arguments.get_mut(list.name) {
                    items.push(Value::from(word.as_str()));
                }
                continue;
            }
            let param = positional
                .next()
                .ok_or_else(|| format!("`{}` does not take “{word}”.", self.name))?;
            let value = match param.kind {
                Kind::List => json!([word]),
                _ => self.value(param, word)?,
            };
            arguments.insert(param.name.to_owned(), value);
        }
        // `--dismiss` is the command line's way to say `accept: false`.
        if let Some(dismiss) = arguments.remove("dismiss") {
            if arguments.contains_key("accept") {
                return Err("Give --accept or --dismiss, not both.".to_owned());
            }
            if dismiss == Value::Bool(true) {
                arguments.insert("accept".to_owned(), Value::Bool(false));
            }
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
            Kind::Signed(limit) => word
                .parse::<i64>()
                .ok()
                .filter(|number| (-limit..=limit).contains(number))
                .map(Value::from)
                .ok_or_else(|| {
                    format!(
                        "{} must be a whole number from -{limit} to {limit}.",
                        param.option()
                    )
                }),
            Kind::Amount(max) => word
                .parse::<u64>()
                .ok()
                .filter(|number| *number <= max)
                .map(Value::from)
                .ok_or_else(|| {
                    format!("{} must be a whole number from 0 to {max}.", param.option())
                }),
            Kind::Switch => match word {
                "on" => Ok(Value::Bool(true)),
                "off" => Ok(Value::Bool(false)),
                _ => Err(format!("`{}` takes on or off, not “{word}”.", self.name)),
            },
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
    let lines = |name: &str, empty: &str, line: &dyn Fn(&Value) -> String| {
        result.get(name).and_then(Value::as_array).map(|entries| {
            let mut text = if entries.is_empty() {
                empty.to_owned()
            } else {
                entries.iter().map(line).collect::<Vec<_>>().join("\n")
            };
            if let Some(dropped) = result["dropped"].as_u64().filter(|dropped| *dropped > 0) {
                text.push_str(&format!("\n[{dropped} older entries were dropped.]"));
            }
            if let Some(policy) = field("policy") {
                text.push_str(&format!("\n{policy}"));
            }
            text
        })
    };
    let word = |entry: &Value, name: &str| {
        entry
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    if let Some(text) = lines("messages", "The console is empty.", &|entry| {
        format!("[{}] {}", word(entry, "level"), word(entry, "text"))
    }) {
        return text;
    }
    if let Some(text) = lines("requests", "No requests were made.", &|entry| {
        let status = match (entry["status"].as_u64(), entry["error"].as_str()) {
            (_, Some(error)) => format!("failed: {error}"),
            (Some(status), _) if status > 0 => status.to_string(),
            _ => "pending".to_owned(),
        };
        let number = entry["id"]
            .as_u64()
            .map(|id| format!("#{id} "))
            .unwrap_or_default();
        let time = entry["duration_ms"]
            .as_u64()
            .map(|ms| format!("  {ms} ms"))
            .unwrap_or_default();
        let mut line = format!(
            "{number}{} {}  {}  {}{time}",
            word(entry, "method"),
            word(entry, "url"),
            status,
            word(entry, "mime"),
        )
        .trim_end()
        .to_owned();
        for (title, name) in [(">", "request_headers"), ("<", "response_headers")] {
            for header in entry[name].as_array().into_iter().flatten() {
                line.push_str(&format!(
                    "\n    {title} {}: {}",
                    header[0].as_str().unwrap_or(""),
                    header[1].as_str().unwrap_or("")
                ));
            }
        }
        if let Some(body) = entry["request_body"].as_str() {
            line.push_str(&format!("\n    body: {body}"));
        }
        if let Some(timing) = entry["timing"].as_object() {
            let phases: Vec<String> = [
                ("dns_ms", "name"),
                ("connect_ms", "connection"),
                ("tls_ms", "TLS"),
                ("wait_ms", "first byte"),
                ("receive_ms", "rest"),
            ]
            .iter()
            .filter_map(|(key, label)| {
                timing
                    .get(*key)
                    .and_then(Value::as_u64)
                    .map(|ms| format!("{label} {ms} ms"))
            })
            .collect();
            if !phases.is_empty() {
                line.push_str(&format!("\n    timing: {}", phases.join(", ")));
            }
        }
        line
    }) {
        return text;
    }
    if let Some(text) = lines("cookies", "There are no cookies.", &|entry| {
        // Without the value, its length says whether there is one.
        let value = match entry.get("value").and_then(Value::as_str) {
            Some(value) => value.to_owned(),
            None => format!(
                "({} characters)",
                entry["value_length"].as_u64().unwrap_or(0)
            ),
        };
        let mut line = format!(
            "{}={value}  {}{}",
            word(entry, "name"),
            word(entry, "domain"),
            word(entry, "path")
        );
        for (name, mark) in [("secure", "secure"), ("http_only", "http-only")] {
            if entry[name] == true {
                line.push_str(&format!("  {mark}"));
            }
        }
        line
    }) {
        return text;
    }
    if let Some(text) = lines("rewrites", "No requests are rewritten.", &|entry| {
        let mut changes = Vec::new();
        if let Some(method) = entry["method"].as_str() {
            changes.push(format!("method {method}"));
        }
        if entry["body"].is_string() {
            changes.push("body replaced".to_owned());
        }
        if let Some(set) = entry["set"].as_object().filter(|set| !set.is_empty()) {
            let fields: Vec<String> = set
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            changes.push(format!("set {}", fields.join(" ")));
        }
        format!("{}  ->  {}", word(entry, "pattern"), changes.join(", "))
    }) {
        return text;
    }
    if let Some(text) = lines("redirects", "No requests are redirected.", &|entry| {
        format!("{}  ->  {}", word(entry, "pattern"), word(entry, "to"))
    }) {
        return text;
    }
    if let Some(text) = lines("rules", "There are no mock rules.", &|entry| {
        format!(
            "{}  {}  {}",
            word(entry, "pattern"),
            entry["status"],
            word(entry, "content_type")
        )
    }) {
        return text;
    }
    if let Some(text) = lines("extra_headers", "No extra headers are set.", &|entry| {
        format!(
            "{}: {}",
            entry[0].as_str().unwrap_or(""),
            entry[1].as_str().unwrap_or("")
        )
    }) {
        return text;
    }
    if let Some(body) = field("text") {
        return body.to_owned();
    }
    if let Some(metrics) = result.get("metrics").and_then(Value::as_array) {
        let mut text: Vec<String> = metrics
            .iter()
            .map(|metric| {
                let about = word(metric, "about");
                let value = match (metric["value"].as_f64(), word(metric, "unit").as_str()) {
                    // No value, and a reason other than the engine.
                    (None, _) if !about.is_empty() => {
                        return format!("{}: {about}", word(metric, "name"));
                    }
                    (None, _) => "not measured by this engine".to_owned(),
                    (Some(value), "") => format!("{value}"),
                    (Some(value), unit) => format!("{value} {unit}"),
                };
                format!(
                    "{}: {value}{}",
                    word(metric, "name"),
                    if about.is_empty() {
                        String::new()
                    } else {
                        format!("  ({about})")
                    }
                )
            })
            .collect();
        if let Some(shifts) = result["shifts"].as_array().filter(|list| !list.is_empty()) {
            text.push("Largest layout shifts:".to_owned());
            for shift in shifts {
                let moved: Vec<String> = shift["elements"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .map(|element| {
                        let at = |name: &str| {
                            let point = &element[name];
                            format!("{},{}", point[0], point[1])
                        };
                        format!(
                            "{} ({} to {})",
                            word(element, "element"),
                            at("from"),
                            at("to")
                        )
                    })
                    .collect();
                text.push(format!(
                    "  {} at {} ms{}  {}",
                    shift["value"],
                    shift["at_ms"],
                    if shift["expected"] == true {
                        " after input"
                    } else {
                        ""
                    },
                    moved.join("; ")
                ));
            }
        }
        for (title, name) in [
            ("Slowest requests", "slowest"),
            ("Largest requests", "largest"),
        ] {
            let entries = result[name]
                .as_array()
                .filter(|entries| !entries.is_empty());
            if let Some(entries) = entries {
                text.push(format!("{title}:"));
                for entry in entries {
                    text.push(format!(
                        "  {} ms  {} bytes  {}",
                        entry["duration_ms"],
                        entry["bytes"],
                        word(entry, "url")
                    ));
                }
            }
        }
        return text.join("\n");
    }
    if let Some(text) = lines("processes", "No process was found.", &|entry| {
        format!(
            "{:>8} MiB  {}  (pid {})",
            entry["rss_kb"].as_u64().unwrap_or(0) / 1024,
            word(entry, "name"),
            entry["pid"]
        )
    }) {
        return format!("{text}\n{}", field("message").unwrap_or(""))
            .trim_end()
            .to_owned();
    }
    if let Some(text) = lines(
        "problems",
        "No problem was found by these checks.",
        &|entry| {
            let reference = word(entry, "ref");
            format!(
                "{}: {}{}",
                word(entry, "rule"),
                word(entry, "message"),
                if reference.is_empty() {
                    String::new()
                } else {
                    format!(" [ref={reference}]")
                }
            )
        },
    ) {
        return text;
    }
    if let Some(text) = lines("steps", "The trace is empty.", &|entry| {
        format!(
            "{:>6} ms  {}  {}  {}",
            entry["at_ms"].as_u64().unwrap_or(0),
            word(entry, "call"),
            word(entry, "outcome"),
            word(entry, "url")
        )
        .trim_end()
        .to_owned()
    }) {
        return text;
    }
    if let Some(text) = lines("downloads", "Nothing was downloaded.", &|entry| {
        format!(
            "{}  {}  {}",
            word(entry, "state"),
            word(entry, "path"),
            word(entry, "source")
        )
        .trim_end()
        .to_owned()
    }) {
        return text;
    }
    if let Some(text) = lines(
        "requests_seen",
        "No site asked for a permission.",
        &|entry| {
            format!(
                "{}  {}  {}",
                word(entry, "answer"),
                word(entry, "permission"),
                word(entry, "site")
            )
        },
    ) {
        return text;
    }
    if let Some(text) = lines("dialogs", "No dialogs were opened.", &|entry| {
        format!(
            "{} “{}”: {}",
            word(entry, "type"),
            word(entry, "message"),
            word(entry, "answer")
        )
    }) {
        return text;
    }
    if let Some(content) = field("snapshot").or_else(|| field("content")) {
        let mut text = content.to_owned();
        if result["truncated"] == true {
            match result["next_offset"].as_u64() {
                Some(next) => {
                    text.push_str(&format!(
                        "\n[The page is longer. Go on with offset {next}.]"
                    ));
                }
                None => text.push_str("\n[The page is longer. Ask for more with offset.]"),
            }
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
    fn parameters_are_described_by_small_helpers() {
        // The tool list calls these while compiling; here they run.
        let name = text("name", true, true, "A name.");
        assert_eq!(
            (name.kind, name.required, name.positional, name.option()),
            (Kind::Text, true, true, "--name".to_owned())
        );
        let loud = flag("be_loud", "Louder.");
        assert_eq!(
            (loud.kind, loud.required, loud.option()),
            (Kind::Flag, false, "--be-loud".to_owned())
        );
        let count = number("count", Kind::Signed(9), "How many.");
        assert_eq!((count.kind, count.help), (Kind::Signed(9), "How many."));
        assert!(count.choices.is_empty() && !count.positional);
    }

    #[test]
    fn permission_requests_read_well() {
        assert_eq!(
            render(&json!({ "requests_seen": [], "policy": "Allowed: location." })),
            "No site asked for a permission.
Allowed: location."
        );
        assert_eq!(
            render(&json!({ "requests_seen": [
                { "answer": "denied", "permission": "camera", "site": "https://a.example" },
            ] })),
            "denied  camera  https://a.example"
        );
    }

    #[test]
    fn traces_and_devices_have_commands() {
        let arguments = |tool: &str, text: &str| find(tool).unwrap().arguments(&words(text));
        assert_eq!(
            arguments("trace", "start"),
            Ok(json!({ "action": "start" }))
        );
        assert!(
            arguments("trace", "pause")
                .unwrap_err()
                .contains("one of: start, stop")
        );
        assert_eq!(
            arguments(
                "emulate",
                "--scale 2 --touch on --reduced-motion off --languages pt-BR,en"
            ),
            Ok(
                json!({ "scale": "2", "touch": true, "reduced_motion": false, "languages": "pt-BR,en" })
            )
        );
        assert_eq!(
            arguments("screenshot", "--target #logo --format jpeg --quality 60"),
            Ok(json!({ "target": "#logo", "format": "jpeg", "quality": 60 }))
        );
        assert_eq!(
            render(&json!({ "steps": [
                { "at_ms": 120, "call": "Navigate", "outcome": "ok", "url": "https://a.example/" },
            ] })),
            "   120 ms  Navigate  ok  https://a.example/"
        );
        assert_eq!(render(&json!({ "steps": [] })), "The trace is empty.");
    }

    #[test]
    fn measurements_and_audits_read_well() {
        assert_eq!(
            render(&json!({
                "metrics": [
                    { "name": "Time to first byte", "value": 12.5, "unit": "ms" },
                    { "name": "Largest contentful paint", "value": 80, "unit": "ms", "about": "img “Logo”" },
                    { "name": "Total blocking time", "value": null },
                    { "name": "Interaction to next paint", "value": null, "unit": "ms",
                      "about": "no interaction with the page yet" },
                    { "name": "Cumulative layout shift", "value": 0.25, "unit": "" },
                    { "name": "Requests", "value": 3, "unit": "" },
                ],
                "shifts": [{ "at_ms": 812, "value": 0.25, "expected": false, "elements": [
                    { "element": "img “Banner”", "from": [0, 10], "to": [0, 210] },
                ] }],
                "slowest": [{ "duration_ms": 40, "bytes": 900, "url": "https://a.example/x.js" }],
                "largest": [],
            })),
            "Time to first byte: 12.5 ms\nLargest contentful paint: 80 ms  (img “Logo”)\n\
             Total blocking time: not measured by this engine\n\
             Interaction to next paint: no interaction with the page yet\n\
             Cumulative layout shift: 0.25\nRequests: 3\n\
             Largest layout shifts:\n  0.25 at 812 ms  img “Banner” (0,10 to 0,210)\n\
             Slowest requests:\n  40 ms  900 bytes  https://a.example/x.js"
        );
        assert_eq!(
            render(&json!({
                "processes": [{ "name": "bitter-ui", "pid": 7, "rss_kb": 204_800 }],
                "message": "200 MiB in 1 process; 2 tabs, 1 loaded.",
            })),
            "     200 MiB  bitter-ui  (pid 7)\n200 MiB in 1 process; 2 tabs, 1 loaded."
        );
        assert_eq!(
            render(&json!({ "problems": [
                { "rule": "image-alt", "message": "The image has no text alternative.", "ref": "e4" },
                { "rule": "document-language", "message": "The page names no language." },
            ] })),
            "image-alt: The image has no text alternative. [ref=e4]\n\
             document-language: The page names no language."
        );
        assert_eq!(
            render(&json!({ "problems": [] })),
            "No problem was found by these checks."
        );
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
        let schema = find("block").unwrap().input_schema();
        assert_eq!(schema["properties"]["patterns"]["items"]["type"], "string");
        let schema = find("offline").unwrap().input_schema();
        assert_eq!(schema["properties"]["offline"]["type"], "boolean");
        let schema = find("throttle").unwrap().input_schema();
        assert_eq!(schema["properties"]["kbps"]["minimum"], 0);
        let schema = find("scroll").unwrap().input_schema();
        assert_eq!(schema["properties"]["dy"]["minimum"], -1_000_000);
        let schema = find("dialogs").unwrap().input_schema();
        assert!(schema["properties"].get("dismiss").is_none());
        assert_eq!(schema["properties"]["accept"]["type"], "boolean");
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
        assert_eq!(
            arguments("scroll", "--dy -300 --dx=12 --target main"),
            Ok(json!({ "dy": -300, "dx": 12, "target": "main" }))
        );
        assert_eq!(
            arguments("click", "e1 --double"),
            Ok(json!({ "target": "e1", "double": true }))
        );
        assert_eq!(
            arguments("type", "hello --target #q"),
            Ok(json!({ "text": "hello", "target": "#q" }))
        );
        assert_eq!(
            arguments("drag", "e1 300,200"),
            Ok(json!({ "from": "e1", "to": "300,200" }))
        );
        assert_eq!(
            arguments("fill-form", "#name Ada e4 true"),
            Ok(json!({ "fields": ["#name", "Ada", "e4", "true"] }))
        );
        assert_eq!(
            arguments("upload", "#file a.txt b.png --tab abcd"),
            Ok(json!({ "target": "#file", "files": ["a.txt", "b.png"], "tab": "abcd" }))
        );
        assert_eq!(
            arguments("block", "*.png https://ads.example/*"),
            Ok(json!({ "patterns": ["*.png", "https://ads.example/*"] }))
        );
        assert_eq!(arguments("block", ""), Ok(json!({})));
        assert_eq!(arguments("offline", "on"), Ok(json!({ "offline": true })));
        assert_eq!(arguments("offline", "off"), Ok(json!({ "offline": false })));
        assert_eq!(
            arguments("throttle", "--latency-ms 0 --kbps 256"),
            Ok(json!({ "latency_ms": 0, "kbps": 256 }))
        );
        assert_eq!(
            arguments(
                "set-cookie",
                "https://a.example/ sid 1 --http-only --max-age 60"
            ),
            Ok(
                json!({ "url": "https://a.example/", "name": "sid", "value": "1",
                       "http_only": true, "max_age": 60 })
            )
        );
        assert_eq!(arguments("body", "12"), Ok(json!({ "id": 12 })));
        assert_eq!(
            arguments("workspace", "second"),
            Ok(json!({ "workspace": "second" }))
        );
        assert_eq!(
            arguments("wait", "--network-idle"),
            Ok(json!({ "network_idle": true }))
        );
        assert_eq!(
            arguments("dialogs", "--accept --text yes"),
            Ok(json!({ "accept": true, "text": "yes" }))
        );
        assert_eq!(
            arguments("dialogs", "--dismiss --clear"),
            Ok(json!({ "accept": false, "clear": true }))
        );
        assert_eq!(
            arguments("emulate", "--width 390 --height 844 --color-scheme dark"),
            Ok(json!({ "width": 390, "height": 844, "color_scheme": "dark" }))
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
        assert_eq!(
            find("read")
                .unwrap()
                .arguments(&words("--main --offset 40")),
            Ok(json!({ "main": true, "offset": 40 }))
        );
        assert_eq!(
            find("extract")
                .unwrap()
                .arguments(&words(r#"{"type":"object"}"#)),
            Ok(json!({ "schema": r#"{"type":"object"}"# }))
        );
        assert_eq!(
            find("extract").unwrap().input_schema()["properties"]["schema"]["type"],
            "object"
        );
        assert!(error("screenshot", "--full-page=yes").contains("takes no value"));
        assert!(error("scroll", "--dy far").contains("from -1000000 to 1000000"));
        assert!(error("offline", "maybe").contains("takes on or off"));
        assert!(error("throttle", "--kbps fast").contains("from 0 to"));
        assert_eq!(find("block").unwrap().usage(), "block [PATTERNS...]");
        assert_eq!(find("offline").unwrap().usage(), "offline on|off");
        assert_eq!(find("workspace").unwrap().usage(), "workspace [WORKSPACE]");
        assert!(error("dialogs", "--accept --dismiss").contains("not both"));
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
            render(&json!({ "content": "# A", "truncated": true })).ends_with("more with offset.]")
        );
        assert!(
            render(&json!({ "content": "# A", "truncated": true, "next_offset": 3 }))
                .ends_with("Go on with offset 3.]")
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
        assert_eq!(render(&json!({ "messages": [] })), "The console is empty.");
        assert_eq!(
            render(&json!({ "dropped": 3, "messages": [
                { "level": "error", "text": "boom" }, { "level": "log", "text": "hi" },
            ] })),
            "[error] boom\n[log] hi\n[3 older entries were dropped.]"
        );
        assert_eq!(
            render(&json!({ "downloads": [] })),
            "Nothing was downloaded."
        );
        assert_eq!(
            render(&json!({ "downloads": [
                { "state": "finished", "path": "/d/a.zip", "source": "https://a.example/a.zip" },
            ] })),
            "finished  /d/a.zip  https://a.example/a.zip"
        );
        assert_eq!(render(&json!({ "requests": [] })), "No requests were made.");
        assert_eq!(
            render(&json!({ "requests": [{
                "id": 4, "method": "GET", "url": "https://a.example/", "status": 200,
                "mime": "text/html", "duration_ms": 12,
                "request_headers": [["Accept", "*/*"]], "response_headers": [["Server", "x"]],
            }] })),
            "#4 GET https://a.example/  200  text/html  12 ms\n    > Accept: */*\n    < Server: x"
        );
        assert_eq!(
            render(&json!({ "requests": [{
                "id": 5, "method": "POST", "url": "https://a.example/api", "status": 201,
                "mime": "application/json", "request_body": "{\"a\":1}",
                "timing": { "start_ms": 3, "dns_ms": 1, "connect_ms": 2, "tls_ms": 0,
                            "wait_ms": 40, "receive_ms": 5, "total_ms": 48 },
            }] })),
            "#5 POST https://a.example/api  201  application/json\n    body: {\"a\":1}\n    \
             timing: name 1 ms, connection 2 ms, TLS 0 ms, first byte 40 ms, rest 5 ms"
        );
        assert_eq!(render(&json!({ "cookies": [] })), "There are no cookies.");
        assert_eq!(
            render(&json!({ "cookies": [{
                "name": "sid", "value": "1", "domain": "a.example", "path": "/",
                "secure": true, "http_only": true,
            }] })),
            "sid=1  a.example/  secure  http-only"
        );
        assert_eq!(
            render(&json!({ "cookies": [{
                "name": "sid", "value_length": 32, "domain": "a.example", "path": "/",
            }] })),
            "sid=(32 characters)  a.example/"
        );
        // The MCP server does not offer the values.
        let cookies = find("cookies").unwrap();
        assert!(cookies.input_schema()["properties"].get("values").is_none());
        assert_eq!(
            cookies.arguments(&words("--values")),
            Ok(json!({ "values": true }))
        );
        assert_eq!(
            render(&json!({ "rules": [
                { "pattern": "*/api", "status": 200, "content_type": "application/json" },
            ] })),
            "*/api  200  application/json"
        );
        assert_eq!(
            render(&json!({ "extra_headers": [["X-Test", "1"]] })),
            "X-Test: 1"
        );
        assert_eq!(
            render(&json!({ "text": "{\"a\":1}", "size": 7 })),
            "{\"a\":1}"
        );
        assert_eq!(
            render(&json!({ "requests": [
                { "method": "GET", "url": "https://a.example/", "status": 200, "mime": "text/html" },
                { "method": "GET", "url": "https://a.example/x", "status": 0, "error": "refused" },
                { "method": "POST", "url": "https://a.example/y", "status": 0 },
            ] })),
            "GET https://a.example/  200  text/html\nGET https://a.example/x  failed: refused\n\
             POST https://a.example/y  pending"
        );
        assert_eq!(
            render(&json!({ "dialogs": [], "policy": "The next dialogs are dismissed." })),
            "No dialogs were opened.\nThe next dialogs are dismissed."
        );
        assert_eq!(
            render(&json!({ "dialogs": [
                { "type": "confirm", "message": "Sure?", "answer": "dismissed" },
            ] })),
            "confirm “Sure?”: dismissed"
        );
    }
}
