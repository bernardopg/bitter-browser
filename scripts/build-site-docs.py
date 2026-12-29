#!/usr/bin/env python3
"""Writes the usage guides of docs/ as pages of the website.

    scripts/build-site-docs.py OUT_DIR

The guides have one source, the Markdown files of the repository. This
script renders the ones a person who uses the browser needs into
OUT_DIR/docs/NAME/index.html, with an index at OUT_DIR/docs/, and adds
them to OUT_DIR/sitemap.xml. scripts/build-site.sh runs it.

Links between published guides become links between their pages; links to
anything else in the repository go to GitHub. Pictures are copied next to
the pages, so the site still loads nothing from third parties.

Needs Python-Markdown (python3-markdown on Debian and Ubuntu,
python-markdown on Arch).
"""

import html
import posixpath
import re
import shutil
import sys
from pathlib import Path

import markdown

ROOT = Path(__file__).resolve().parent.parent
SITE = "https://browser.bebitterbebetter.com.br"
REPOSITORY = "https://github.com/bernardopg/bitter-browser/blob/main/"

# (page name, source, title, what it covers, group)
GUIDES = [
    ("daily-browsing", "docs/daily-browsing.md", "Using the browser",
     "Shortcuts, profiles, pins, folders, tabs, split view, memory saver, layout and Zen Mode, "
     "permissions, private tabs, privacy, downloads, bookmarks, proxy and the command line.", "Browse"),
    ("developer-tools", "docs/developer-tools.md", "Developer tools",
     "Inspect Grid and Flexbox overlays, edit CSS, follow requests, check site data and read the timeline.", "Browse"),
    ("distribution", "docs/distribution.md", "Install and desktop integration",
     "Every install channel and supported system, how to verify a download, the default browser "
     "on each desktop, upgrading and uninstalling.", "Browse"),
    ("profile", "docs/profile.md", "Profiles and local data",
     "Where your data is, how it is encrypted, key protection, moving from an earlier version "
     "and recovery.", "Browse"),
    ("backup", "docs/backup.md", "Backup, export and import",
     "Moving bookmarks and history between browsers and computers.", "Browse"),
    ("navigation-policy", "docs/navigation-policy.md", "Navigation policy",
     "Which addresses the browser loads, and who may ask for them.", "Browse"),
    ("agents", "docs/agents.md", "Automation for scripts and AI agents",
     "The safety model, the command line, sessions and profiles, the MCP server, headless mode, "
     "the control protocol and the limits.", "Automate"),
    ("agent-setup", "docs/agent-setup.md", "Set up for AI agents",
     "Install the browser and connect it to Claude Code, Codex, Gemini CLI, Cursor, VS Code, Zed, "
     "OpenCode and other agent tools, with any model provider.", "Automate"),
    ("agent-tools", "docs/agent-tools.md", "Automation tools",
     "Every tool with its command, MCP name, protocol method and parameters.", "Automate"),
    ("agent-benchmark", "docs/agent-benchmark.md", "Automation benchmark",
     "The MCP server measured against Playwright MCP and Chrome DevTools MCP on the same pages.", "Automate"),
    ("performance", "docs/performance.md", "Performance and soak",
     "How startup, navigation, memory and long runs are measured, and the latest results.", "Project"),
    ("support", "docs/support.md", "Release and support contract",
     "What is supported, with the CI job behind each system, runtime policy and defaults.", "Project"),
    ("sandbox", "docs/sandbox.md", "Sandbox and page boundaries",
     "Sandbox layers, permissions and measurements by package and architecture.", "Project"),
    ("security-logging", "docs/security-logging.md", "Logging and privacy",
     "Diagnostic levels, automation records and retention.", "Project"),
    ("threat-model", "docs/threat-model.md", "Threat model",
     "Trust boundaries, threats and what is verified.", "Project"),
    ("changelog", "CHANGELOG.md", "Changelog",
     "What changed in each release.", "Project"),
]
BY_SOURCE = {source: name for name, source, *_ in GUIDES}

PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>{title} — Bitter Browser</title>
<meta name="description" content="{description}">
<meta name="theme-color" content="#1c110d">
<link rel="canonical" href="{canonical}">
<link rel="icon" href="/assets/icon/favicon.svg" type="image/svg+xml">
<link rel="icon" href="/assets/icon/favicon.ico" sizes="16x16 32x32 48x48">
<link rel="apple-touch-icon" href="/assets/icon/apple-touch-icon.png">
<link rel="stylesheet" href="/style.css">
<meta property="og:title" content="{title} — Bitter Browser">
<meta property="og:image" content="{site}/assets/social/og-image.png">
<meta name="twitter:card" content="summary_large_image">
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="site-header">
  <div class="wrap">
    <a class="logo" href="/" aria-label="Bitter Browser home"><img src="/assets/logo/lockup-paper.svg" alt="Bitter Browser" width="178" height="28"></a>
    <nav aria-label="Main">
      <a class="wide" href="/#features">Features</a>
      <a href="/docs/" aria-current="page">Docs</a>
      <a class="wide" href="/brand/">Brand</a>
      <a class="wide" href="https://github.com/bernardopg/bitter-browser">GitHub</a>
      <a class="pill" href="/#install">Install</a>
    </nav>
  </div>
</header>

<main id="main" class="paper docs">
  <div class="wrap docs-layout">
    <nav class="docs-nav" aria-label="Documentation">
{menu}
    </nav>
    <article class="prose">
{body}
    </article>
  </div>
</main>

<footer>
  <div class="wrap">
    <div><strong class="brand-name">Bitter Browser</strong> · The web, unsweetened. · MPL-2.0<br><small>This site sets no cookies, runs no analytics and loads nothing from third parties.</small></div>
    <nav aria-label="Footer">
      <a href="/docs/">Documentation</a>
      <a href="https://github.com/bernardopg/bitter-browser">Source</a>
      <a href="https://github.com/bernardopg/bitter-browser/releases">Releases</a>
      <a href="/brand/">Brand &amp; media kit</a>
      <a href="https://bebitterbebetter.com.br/">Be Bitter, Be Better</a>
    </nav>
  </div>
</footer>
</body>
</html>
"""


def anchor(value, separator):
    """The anchor GitHub gives a heading, so links written for GitHub work here."""
    value = re.sub(r"[^\w\- ]", "", value.strip().lower())
    return value.replace(" ", separator)


def menu(current):
    lines, group = [], None
    for name, _, title, _, section in GUIDES:
        if section != group:
            if group is not None:
                lines.append("      </ul>")
            lines.append(f"      <p>{html.escape(section)}</p>")
            lines.append("      <ul>")
            group = section
        mark = ' aria-current="page"' if name == current else ""
        lines.append(f'        <li><a href="/docs/{name}/"{mark}>{html.escape(title)}</a></li>')
    lines.append("      </ul>")
    return "\n".join(lines)


def rewrite(body, source, out):
    """Points the links and pictures of a rendered guide at the site."""
    folder = posixpath.dirname(source)

    def target(address):
        path, _, fragment = address.partition("#")
        return posixpath.normpath(posixpath.join(folder, path)), ("#" + fragment if fragment else "")

    def link(match):
        address = html.unescape(match.group(1))
        if re.match(r"[a-z][a-z0-9+.-]*:|#|/", address, re.I):
            return match.group(0)
        path, fragment = target(address)
        if path in BY_SOURCE:
            address = f"/docs/{BY_SOURCE[path]}/{fragment}"
        else:
            address = REPOSITORY + path + fragment
        return f'href="{html.escape(address)}"'

    def picture(match):
        address = html.unescape(match.group(1))
        if re.match(r"[a-z][a-z0-9+.-]*:|/", address, re.I):
            return match.group(0)
        path, _ = target(address)
        media = out / "docs" / "media"
        media.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / path, media / posixpath.basename(path))
        return f'src="/docs/media/{html.escape(posixpath.basename(path))}"'

    body = re.sub(r'href="([^"]*)"', link, body)
    return re.sub(r'src="([^"]*)"', picture, body)


def render(source, out):
    text = (ROOT / source).read_text(encoding="utf-8")
    converter = markdown.Markdown(
        extensions=["tables", "fenced_code", "sane_lists", "toc"],
        extension_configs={"toc": {"slugify": anchor, "toc_depth": "2-3"}},
    )
    body = converter.convert(text)
    # A wide table scrolls inside its own box, not the page.
    body = body.replace("<table>", '<div class="table"><table>').replace("</table>", "</table></div>")
    return rewrite(body, source, out), converter.toc


def write(out, name, title, description, body):
    folder = out / "docs" / name if name else out / "docs"
    folder.mkdir(parents=True, exist_ok=True)
    canonical = f"{SITE}/docs/{name}/" if name else f"{SITE}/docs/"
    (folder / "index.html").write_text(PAGE.format(
        title=html.escape(title), description=html.escape(description), canonical=canonical,
        site=SITE, menu=menu(name), body=body), encoding="utf-8")
    return canonical


def main():
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    out = Path(sys.argv[1])
    addresses = []

    cards, group = [], None
    for name, _, title, description, section in GUIDES:
        if section != group:
            if group is not None:
                cards.append("</div>")
            cards.append(f"<h2>{html.escape(section)}</h2>")
            cards.append('<div class="doc-cards">')
            group = section
        cards.append(f'<a class="doc-card" href="/docs/{name}/"><strong>{html.escape(title)}</strong>'
                     f"<span>{html.escape(description)}</span></a>")
    cards.append("</div>")
    index = ("<h1>Documentation</h1>\n<p>How to install and use Bitter Browser, and how to drive it "
             "from scripts and AI agents. These pages are the guides of the "
             '<a href="https://github.com/bernardopg/bitter-browser">repository</a>, '
             "published with every change.</p>\n" + "\n".join(cards))
    addresses.append(write(out, "", "Documentation",
                           "How to install and use Bitter Browser, and how to drive it from scripts and AI agents.",
                           index))

    for name, source, title, description, _ in GUIDES:
        body, contents = render(source, out)
        if contents.count("<li>") > 2:
            body = body.replace("</h1>", '</h1>\n<details class="contents"><summary>On this page</summary>'
                                + contents + "</details>", 1)
        addresses.append(write(out, name, title, description, body))

    sitemap = out / "sitemap.xml"
    text = sitemap.read_text(encoding="utf-8")
    entries = "".join(f"  <url><loc>{address}</loc></url>\n" for address in addresses)
    sitemap.write_text(text.replace("</urlset>", entries + "</urlset>"), encoding="utf-8")
    print(f"Wrote {len(addresses)} documentation pages to {out / 'docs'}")


if __name__ == "__main__":
    main()
