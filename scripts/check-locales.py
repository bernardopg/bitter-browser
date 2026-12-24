#!/usr/bin/env python3
"""Checks that the text a person reads goes through the catalog.

    scripts/check-locales.py [--template FILE | --self-test]

Every string literal of the interface that reads like text must be a key of
locales/en-US.json, or be on the list of what stays in English below. A key
that no code uses is an error too. --template writes the catalog as a gettext
template (.pot), with the places each text is used.

A key handed straight to a widget is an error as well. It does not see one
that reaches the widget through a variable without a lookup; the test
window::a11y_tests::every_text_comes_from_the_catalog does.
"""
import argparse
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "locales/en-US.json"
CRATES = ("bitter-ui", "bitter-core", "bitter-cli")

# Files whose text goes to a program, a log or a terminal, not to the window.
PROGRAMS = {
    "bitter-ui/src/automation.rs": "answers to automation clients",
    "bitter-ui/src/automation/": "answers to automation clients",
    "bitter-ui/src/window/automation": "answers to automation clients",
    "bitter-ui/src/headless.rs": "messages in the terminal of an automation run",
    "bitter-ui/src/inspect.rs": "messages in the terminal of --inspect-profile",
    "bitter-ui/src/contrast.rs": "measurements of the tests",
}
# Calls whose text goes to the log, the terminal or a developer.
LOG = {
    "debug!", "info!", "warn!", "error!", "trace!", "panic!", "unreachable!",
    "assert!", "assert_eq!", "debug_assert!", "expect", "eprintln!",
    "println!", "startup_step",
}
# Calls and macros that take names, not text.
NAMES_ONLY = {"env!", "var", "var_os", "set_var", "symbol", "include_str!"}
# Names and codes that are the same in every language.
SAME = {
    "Bitter Browser", "Bitter DevTools", "WebKitGTK", "JavaScript", "DOM",
    "EasyList", "EasyPrivacy", "DuckDuckGo", "Brave Search", "Google",
    "HttpOnly", "SameSite", "Lax", "Strict", "English (US)",
    "Português (Brasil)", "MIT", "Escape", "YYYY-MM-DD HH:MM",
    "Ctrl+9", "Ctrl+Q",
}
# What else stays as it is, by file, with the reason.
KEPT = {
    "bitter-ui/src/app.rs": {
        "Agent": "the name of a profile, kept on disk",
        "{} could not be written: {error}": "a message in the terminal",
        "Agent temporary": "the name of a profile, kept on disk",
        "{AGENT_PROFILE} {session}": "the name of a profile, kept on disk",
        "Automation of this window ended. The window stays open.": "an answer to a program",
        "NAME": "a value in --help", "WHAT": "a value in --help",
        "HOST,HOST": "a value in --help", "GRANT,GRANT": "a value in --help",
        "ZONE": "a value in --help", "HOSTS": "a value in --help",
        "PID": "a value in --help", "DIR": "a value in --help",
    },
    "bitter-ui/src/commands.rs": {
        "speed dial": "a search word", "actual size": "a search word",
        "local storage": "a search word", "session storage": "a search word",
        "select element": "a search word", "Control": "a key's name in GTK",
        "Primary": "a key's name in GTK", "Ctrl": "a key's label",
        "Page Down": "a key's label", "Page Up": "a key's label",
    },
    "bitter-ui/src/default_browser.rs": {
        "Default Applications": "a section of mimeapps.list",
        "{DESKTOP_ID} is not installed": "a message in the log",
    },
    "bitter-ui/src/dialogs.rs": {
        "Bitter Browser {}\nWebKitGTK {}.{}.{}\nGTK {}.{}.{}\nlibadwaita {}.{}.{}\n":
            "debug information, sent in reports",
    },
    "bitter-ui/src/downloads.rs": {
        "Downloads": "the folder's name", "in progress": "a state for programs",
    },
    "bitter-ui/src/internal_pages.rs": {"page-newtab page-private": "CSS classes"},
    "bitter-ui/src/keyring.rs": {
        "Completed": "a D-Bus signal", "Prompt": "a D-Bus method",
        "Bitter Browser profile “{name}”": "the item's name in the keyring",
    },
    "bitter-ui/src/preferences.rs": {
        "Bitter Browser {} · WebKitGTK {}.{}.{}": "names and versions",
    },
    "bitter-ui/src/sandbox.rs": {"registry.{}.bin": "a file name"},
    "bitter-ui/src/window/console_panel.rs": {
        "Uncaught {}": "how JavaScript engines report an error",
    },
    "bitter-ui/src/window/panels/engine.rs": {"Target.": "a protocol name"},
    "bitter-ui/src/window/panels/profile.rs": {
        "Inspector": "a value in a heap snapshot",
        "CPU   {} {:.1}%    {} {:.1}%   ({} {})": "a unit",
        "\n{} (MiB)      {} → {}     {}": "a unit",
    },
    "bitter-ui/src/window/panels/network.rs": {"Referer": "an HTTP header"},
    "bitter-ui/src/window/panels/network/export.rs": {
        "# The body holds a NUL byte and is left out.": "a comment in a shell command",
    },
    "bitter-core/src/profiles.rs": {
        "Default": "the name of a profile, kept on disk",
    },
    "bitter-core/src/vault.rs": {
        "Vault({})": "debug output", "Key::Raw(…)": "debug output",
        "Key::Password(…)": "debug output",
    },
    "bitter-cli/src/lib.rs": {"Bitter Browser {VERSION}": "a name and a version"},
}
# Calls that put their text on the screen as it is. A key handed to one of
# them without a lookup stays in English.
SHOWN = {
    "add_response", "append", "append_item", "append_section", "body",
    "button_label", "description", "heading", "label", "markup",
    "placeholder_text", "set_body", "set_button_label", "set_description",
    "set_heading", "set_label", "set_markup", "set_placeholder_text",
    "set_subtitle", "set_text", "set_title", "set_tooltip_text", "subtitle",
    "title", "tooltip_text",
}
# Details inside "gave an unexpected answer ({detail})" and beside a path:
# they name an internal part, for a report.
DETAIL_CALLS = {"protocol", "other"}

TOKEN = re.compile(
    r"""//[^\n]*|/\*.*?\*/|b?r(\#*)".*?"\1|b?"(?:[^"\\]|\\.)*"|"""
    r"""b?'(?:[^'\\\n]|\\[^\n]+?)'|[A-Za-z_][A-Za-z_0-9]*!?|\S""",
    re.S,
)


def tokens(text):
    return [
        (match[0], match.start())
        for match in TOKEN.finditer(text)
        if not match[0].startswith(("//", "/*"))
    ]


def without_tests(items):
    """Leaves out attributes, and items that only the tests have."""
    kept, at = [], 0
    while at < len(items):
        if items[at][0] != "#" or at + 1 == len(items) or items[at + 1][0] not in "[!":
            kept.append(items[at])
            at += 1
            continue
        start = at + (2 if items[at + 1][0] == "[" else 3)
        end, depth = start, 1
        while depth:
            depth += (items[end][0] == "[") - (items[end][0] == "]")
            end += 1
        inside = items[start:end - 1]
        at = end
        name = "".join(token for token, _ in inside)
        if name in ("cfg(test)", "test", "gtk4::test"):
            depth = 0
            while at < len(items):
                token = items[at][0]
                if token in ("(", "[", "{"):
                    depth += 1
                elif token in (")", "]", "}"):
                    depth -= 1
                    if depth < 0:
                        break
                    if depth == 0 and token == "}":
                        at += 1
                        break
                elif token in (";", ",") and depth == 0:
                    at += 1
                    break
                at += 1
        elif name.startswith("error("):
            # The messages of an error type.
            kept.extend(inside)
    return kept


def value(token):
    if re.match(r"b?r", token):
        return token[token.index('"') + 1:token.rindex('"')]
    text = re.sub(r"\\\n\s*", "", token[token.index('"') + 1:-1])
    plain = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}

    def unescape(match):
        code = match[1] or match[2]
        return chr(int(code, 16)) if code else plain.get(match[3], match[3])

    return re.sub(r"\\(?:u\{([0-9a-fA-F]+)\}|x([0-9a-fA-F]{2})|(.))", unescape, text)


def literals(text):
    """Each string with its line and the calls around it."""
    calls = []
    items = without_tests(tokens(text))
    for index, (token, at) in enumerate(items):
        if token == "{" and index and not items[index - 1][0].endswith("!"):
            calls.append("{")
        elif token in ("(", "[", "{"):
            calls.append(items[index - 1][0] if index else "")
        elif token in (")", "]", "}"):
            if calls:
                calls.pop()
        elif token.endswith('"') and token[0] in '"br':
            yield value(token), text.count("\n", 0, at) + 1, list(calls)


def reads_like_text(text):
    """Whether a person would read this, rather than a program."""
    if "\n" in text and re.search(r"[;{}]\n|^\s*(<|CREATE|SELECT|INSERT)", text):
        return False  # a page, a script, a style sheet or SQL
    if re.match(r"\s*(<|\(\(|return \(|void |class=|win\.|JSON\.|HTTP/|const |SELECT |INSERT |UPDATE |DELETE |CREATE |PRAGMA |VACUUM)", text):
        return False
    if re.search(r"'(none|self)'|@media", text):
        return False
    text = re.sub(r"\{\{|\}\}", " ", text)
    text = re.sub(r"\{[^{}]*\}", " ", text)
    if re.fullmatch(r"\s*[A-Z][A-Z0-9_]*\s*", text):
        return False  # GET, PATH
    if re.fullmatch(r"\S+", text.strip()) and re.search(r"[a-z][A-Z]|[._/:=-]\w|\w[;=]", text):
        return False  # Target.pause, OpenSession, Content-Type
    if re.search(r"\s", text.strip()) and re.search(r"(?<![\w.<>=/-])[^\W\d_]{3,}(?![\w=:(-])", text):
        return True
    return bool(re.match(r"\W*[A-Z][a-z]+", text))


def staying(name, text, calls):
    if name == "bitter-ui/src/app.rs" and text.startswith("--"):
        return True  # what is wrong with an option, in the terminal
    if text in SAME or any(call in LOG for call in calls):
        return True
    if calls and calls[-1] in NAMES_ONLY | DETAIL_CALLS:
        return True
    return text in KEPT.get(name, {})


def problems(name, text, catalog, used):
    if any(name.startswith(prefix) for prefix in PROGRAMS):
        return
    for found, line, calls in literals(text):
        if found in catalog:
            used.setdefault(found, []).append(f"crates/{name}:{line}")
            shown_by = [call for call in calls if call != "Some"][-1:]
            if shown_by and shown_by[0] in SHOWN and found not in SAME:
                yield line, "a key shown without tr()", found
        elif calls and calls[-1] == "tr":
            yield line, "missing English key", found
        elif reads_like_text(found) and not staying(name, found, calls):
            yield line, "text outside the catalog", found


def template(catalog, used):
    def quoted(text):
        return json.dumps(text, ensure_ascii=False)

    out = [
        "# The text of Bitter Browser, from locales/en-US.json.",
        'msgid ""', 'msgstr ""',
        '"Project-Id-Version: bitter-browser\\n"',
        '"Content-Type: text/plain; charset=UTF-8\\n"',
        '"Content-Transfer-Encoding: 8bit\\n"',
    ]
    for key in catalog:
        out.append("")
        out.extend(f"#: {place}" for place in used[key])
        out.extend([f"msgid {quoted(key)}", 'msgstr ""'])
    return "\n".join(out) + "\n"


def self_test():
    """The kinds of text the check finds, and what it leaves alone."""
    code = r'''
        /// "A comment with words"
        #[error("the file is broken")]
        fn shown() {
            button.set_label("Save the page");
            dialog.add_responses(&[("cancel", "Cancel")]);
            label.set_text(&format!("{count} older {} dropped", noun));
            label.set_text(tr("Not in the catalog"));
            label.set_text(tr("Known text"));
            row.set_tooltip_text(Some("Split \
                over lines"));
            menu.append(Some("Known text"), None);
            label.set_text(tr(match title { "Known text" => title, _ => "" }));
            tracing::warn!("Could not save: {error}");
            page.set_name("network-output");
            channel.send("Target.sendMessage");
            view.run("(() => { return 1; })()");
        }
        #[cfg(test)]
        mod tests { fn it() { press("Only in a test"); } }
        fn after() { toast("After the tests"); }
    '''
    used = {}
    found = [text for _, _, text in problems("x.rs", code, {"Known text"}, used)]
    expected = [
        "the file is broken", "Save the page", "Cancel",
        "{count} older {} dropped", "Not in the catalog", "Split over lines",
        "Known text", "After the tests",
    ]
    assert found == expected, found
    assert used == {"Known text": ["crates/x.rs:9", "crates/x.rs:12", "crates/x.rs:13"]}, used
    print("Self-test passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--template", type=Path, metavar="FILE")
    parser.add_argument("--self-test", action="store_true")
    options = parser.parse_args()
    if options.self_test:
        self_test()
        return 0
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))
    used, failed = {}, False
    for crate in CRATES:
        for path in sorted((ROOT / "crates" / crate / "src").rglob("*.rs")):
            name = str(path.relative_to(ROOT / "crates"))
            if path.stem.endswith("tests") or "test_support" in name:
                continue
            for line, reason, text in problems(
                name, path.read_text(encoding="utf-8"), catalog, used
            ):
                print(f"crates/{name}:{line}: {reason}: {text!r}", file=sys.stderr)
                failed = True
    for key in catalog:
        if key not in used:
            print(f"locales/en-US.json: no code uses {key!r}", file=sys.stderr)
            failed = True
    if failed:
        return 1
    if options.template:
        options.template.write_text(template(catalog, used), encoding="utf-8")
    print(f"Checked the text of {', '.join(CRATES)} against {len(catalog)} keys")
    return 0


if __name__ == "__main__":
    sys.exit(main())
