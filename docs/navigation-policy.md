# Navigation policy

This page says which addresses Bitter Browser loads, who may ask for them,
and what happens to the rest. It is the written policy for SEC-02. The rules
are in `crates/bitter-ui/src/navigation.rs` (navigations a page starts) and in
`navigation_target` and `external_uri` in `crates/bitter-ui/src/window.rs`
(addresses you type and links from other applications).

## Who asks

| Source | Examples | Checked by |
| --- | --- | --- |
| You, in the address bar | Typing an address or a search | `navigation_target` |
| Another application | A link opened from a mail client, `bitter-cli <url>` | `external_uri` |
| A page | A link, a script, a redirect, a frame, a form | `navigation::decide` |
| The browser | Session restore, reload, back and forward, internal pages | Not checked again |

The browser's own loads were checked when they were first made. Moving back
and forward in a tab's history and reloading are never refused.

## Addresses you type and links from other applications

| Address | Result |
| --- | --- |
| `http:` and `https:` with a host | Loaded |
| `file:` | Loaded |
| `bitter://newtab`, `bitter://history`, `bitter://bookmarks`, `bitter://settings`, `about:blank` | Loaded when typed. Another application cannot open them. |
| A host name without a scheme, such as `example.org` or `localhost:8080` | Loaded as `https://…` |
| Any other scheme | Refused: "This address scheme is unavailable." |
| `http://` or `https://` without a host | Refused: "Enter a complete web address." |
| Text that is not an address | Searched with the provider chosen in Preferences |

## Navigations a page starts

| Target | From a web page | From a local file (`file:`) | From an internal page (`bitter:`) |
| --- | --- | --- | --- |
| `http:`, `https:` | Loaded | Loaded | Loaded |
| `about:blank`, `about:srcdoc` | Loaded | Loaded | Loaded |
| `blob:`, `data:`, `javascript:` | Left to the engine's own rules | Same | Same |
| `file:` | **Refused** | Loaded | **Refused** |
| `bitter:` | **Refused** | **Refused** | Loaded |
| Other `about:` pages, `view-source:`, `vbscript:`, `chrome:`, `jar:` | **Refused** | **Refused** | **Refused** |
| An address without a well-formed scheme | **Refused** | **Refused** | **Refused** |
| Any other scheme (`mailto:`, `tel:`, `magnet:`, an application's own) | **Asked**, after a click or key press only | Same | Same |

The same rules apply to frames inside a page.

- **Refused** navigations leave the page where it is. When your own click
  was refused, a short notice says why. A script gets no notice, so a page
  cannot fill the window with them.
- **Asked** navigations open a question, "Open in another application?",
  which names the site, the kind of link and the address. Cancel is the
  default answer. Without a click or key press the request is refused, and
  one question is open at a time, so a page cannot open applications by
  itself or stack questions.
- The delete and edit links of the History and Bookmarks pages work from
  those pages only. A web page that links to the same address is refused.

## New windows, redirects and downloads

- A link that asks for a new window opens as a tab. A window that a script
  opens with `window.open` needs a click or key press, and opens as a tab
  that keeps its connection to the page that opened it.
- A link opened from a private tab opens in a private tab.
- A server redirect is checked against the page that redirected, and it
  stays on the web: only `http:` and `https:` targets are followed. A
  redirect to `file:`, `bitter:`, `data:`, `javascript:`, `about:` or
  another application is refused, whether the browser or the engine
  refuses it. The tab then shows "This page was blocked" (or the engine's
  failure page) at the address of the page that redirected, never at the
  refused one, so trying again asks the site again and the saved session
  never holds the refused address.
- HTTPS-only mode, when on, upgrades `http:` pages before they are asked
  for and asks before falling back; see [HTTPS-only mode](#https-only-mode)
  and [Daily browsing](daily-browsing.md#privacy).
- A response the engine cannot display, or one marked as an attachment,
  becomes a download with a safe file name. A file is never opened by the
  browser on its own.

## Secure connections

What happens to `https:` pages, what the engine does with plain HTTP inside
them, and how a page that moves to plain HTTP is handled. The results below
were measured with WebKitGTK 2.54.5, glib-networking 2.90.1 and GnuTLS
3.8.14 on 2026-12-16; the tests named in [How it is tested](#how-it-is-tested)
hold each one, so a change of engine that alters a result fails there.

### Certificates

A page whose certificate the engine refuses is replaced by a blocking page,
"Secure connection failed", with no way past it. The address bar keeps the
address and shows the connection as not secure; the site gets no request,
and the page is not added to history. The page says why:

| Certificate | Reason shown |
| --- | --- |
| Expired | The certificate has expired. If your computer's date is wrong, correct it and try again. |
| Not valid yet | The certificate is not valid yet. If your computer's date is wrong, correct it and try again. |
| Issued for another host | The certificate was issued for another site. |
| Self-signed, or from an authority the system does not trust | The certificate is not from an authority this browser trusts. |
| Revoked, where the engine reports it | The certificate was revoked by its issuer. |
| Signed with an algorithm the engine refuses | The certificate uses an algorithm that is no longer secure. |
| Anything else | The site's certificate could not be verified. |

When the engine reports several problems, the first row that applies is
shown.

- **Revocation is not checked.** The engine never asks the certificate's
  revocation list or OCSP responder: a certificate that names them loads,
  and neither address gets a request. A revoked certificate is therefore
  accepted until it expires.
- **Trying again after a refusal** sometimes ends with the general page,
  "Could not load this page", instead of the reason: the engine then reports
  the refused handshake as a cancelled connection. The site still gets no
  request. A new attempt usually shows the reason again.

### Mixed content

An `https:` page that asks for plain HTTP resources of its own host
(`http://` with the same name):

| Resource | Result |
| --- | --- |
| Script (`<script src>`) | Blocked; no request is sent |
| Style sheet (`<link rel=stylesheet>`) | Blocked; no request is sent |
| Frame (`<iframe>`) | Blocked; no request is sent |
| `fetch` | Blocked; no request is sent |
| Image (`<img>`) | Upgraded: asked for over HTTPS instead |
| Image from an IP address | Blocked; no request is sent (the engine upgrades host names only) |
| Image from `127.0.0.1` | Loaded over plain HTTP: loopback counts as secure |
| Script from `127.0.0.1` | Blocked; no request is sent |
| Form whose target is `http:` | Sent without a question; the page that answers is plain HTTP |

The address bar shows the page as secure while nothing insecure was loaded,
and as not secure once a form sends you to a plain HTTP page. The engine's
own signal for insecure content (`insecure-content-detected`) was not
emitted in any of these cases, so the browser does not rely on it.

### Downgrades

A trusted `https:` page that redirects to `http:`:

- **HTTPS-only mode off:** the redirect is followed, and the address bar
  shows the plain page as not secure.
- **HTTPS-only mode on:** the HTTPS version of the target is asked for
  instead, and no plain request is sent. If that answers, the page loads
  as secure. If it sends the browser back to HTTP again, the site has no
  secure version: "Secure connection unavailable" asks before the plain
  page is opened, and no plain request has left. Addresses on loopback
  and private networks are never upgraded (see
  [HTTPS-only mode](#https-only-mode)).

### HTTPS-only mode

With the mode on, a page asked for over plain HTTP is asked for over HTTPS
instead, before any request leaves, whichever way it was opened: an
address typed or chosen from the address bar's suggestions, a bookmark or
a history entry, a link, a script or a form of a page, Back and Forward, a
tab restored or brought back after it was put away, an address another
application sends, a new tab or window a page opens, and automation. A
form keeps its method and what it sends.

- **How.** The upgrade is the engine's. A content filter of the mode
  (`https_only::filter_rules`) is in every page and turns each top
  document asked for over plain HTTP into its HTTPS version in the web
  process, before the request is made. The engine changes addresses on
  the default port only: one with another port is blocked instead, and the
  browser asks for its HTTPS version itself. While the filter is being
  compiled, when the browser starts or the mode is turned on, navigations
  to plain pages wait for it. If it cannot be made, they are refused and a
  notice says so.
- **Why not the navigation policy.** WebKitGTK asks the browser about a
  frame's navigation exactly as about the page's own (same type, same
  addresses, no frame), and it reports that a page load started only after
  the request was sent, with the previous page's address when the page
  itself started the navigation. The browser upgraded there until
  2026-12-16: the first plain request of each page was sent, and a script
  on a page that had been upgraded could load the plain page.
- **When the secure version fails.** The failure (no answer, a refused
  certificate, a redirect back to HTTP on the same host) shows "Secure
  connection unavailable" with the plain address. *Continue to HTTP Site*
  adds the host to the mode's exceptions until the browser closes, and the
  plain page opens once the filter has the exception.
- **Exceptions.** Local names (`localhost`, single-label hosts, `.local`,
  `.lan`, `.home`, `.home.arpa`, `.internal`, `.test`), loopback, private
  and link-local addresses, and the hosts the user chose above, stay on
  HTTP.
- **Frames and subresources** are the engine's, as on any page: on a
  secure page the [mixed content](#mixed-content) rules apply, and a frame
  of a local page that is served over plain HTTP loads over plain HTTP.
- **Back and Forward** to a page the engine still keeps in memory show it
  without asking the network, as it was when it was kept.

### A trusted test authority

WebKitGTK 6 offers no way to give a network session a trust anchor.
`webkit_network_session_allow_tls_certificate_for_host` accepts one
certificate for one host whatever is wrong with it, which is an exception,
not an authority. The network process verifies certificates through
glib-networking and GnuTLS, which read the system trust store and no
environment variable (glib-networking reads only `G_TLS_GNUTLS_PRIORITY`):
Debian and Ubuntu build GnuTLS with the file
`/etc/ssl/certs/ca-certificates.crt`, Arch, Fedora and openSUSE with the
p11-kit trust module, whose source directories are compiled in. A p11-kit
configuration in the user's home would work only on the second kind.

So `scripts/test-authority.sh` makes a disposable authority for each run and
runs its command in a private mount namespace in which every system trust
location (bundle files, `/etc/ssl/certs`, the p11-kit trust sources) shows
that authority and nothing else. The namespace comes from bubblewrap where a
bubblewrap sandbox can run inside another one, as WebKit's own sandbox must;
on Ubuntu, whose AppArmor profile takes the capabilities of programs started
inside bubblewrap, it comes from passwordless `sudo` and `unshare`, and the
command runs as the calling user again. The web process sandbox stays on in
both. Nothing outside the namespace trusts the authority, and no trust store
is written: the smoke test checks both after its run.

## How it is tested

- `navigation::tests`: well-formed, malformed and script-like addresses from
  each kind of source, with and without a click.
- `window::tests`: typed addresses and links from other applications.
- `window::browser_tests::a_hostile_page_cannot_reach_browser_pages_files_or_other_applications`:
  a page in the real browser tries `bitter:` actions, `file:`, `mailto:` and
  malformed addresses from scripts, frames and a scripted click. It stays
  where it is, history and bookmarks are untouched, and no question opens.
- `window::browser_tests::server_redirects_cannot_reach_files_browser_pages_or_other_applications`:
  a loopback server redirects twice, then to `file:`, `bitter:` actions,
  `mailto:`, `about:`, `vbscript:`, `javascript:` and `data:`. Each load
  ends on a problem page at the site's address; trying again asks the site
  again, no question opens, the session keeps no refused address, and
  history and bookmarks are untouched.
- `window::browser_tests::another_application_is_opened_only_after_a_question`:
  the question's text, default answer and one-at-a-time rule.
- `window::sandbox_tests::a_local_page_reads_no_other_file_and_opens_no_browser_page`
  and `window::sandbox_tests::a_web_page_loads_nothing_from_the_file_system`:
  a page opened from a file and a page from a web server try to read files
  outside their place with `fetch`, `XMLHttpRequest`, scripts, workers,
  frames, links and downloads, and to load a page of the browser. The
  results are listed in
  [Sandbox and page boundaries](sandbox.md#what-a-page-can-reach).
- `window::browser_tests::hostile_titles_and_addresses_cannot_script_internal_pages`:
  stored titles and addresses with markup do not run on internal pages.
- `window::tls_tests` (each test runs itself again under
  `scripts/test-authority.sh`):
  - `a_certificate_from_the_test_authority_makes_a_secure_page`: a
    certificate from the run's authority loads with no errors and a secure
    address bar.
  - `invalid_certificates_are_blocked_with_their_own_reason`: expired, not
    yet valid, wrong host, self-signed and unknown issuer; each shows its
    reason, the address bar says not secure, and the server sees no request.
  - `revocation_is_not_checked_by_the_engine`: a certificate that names a
    revocation list and an OCSP responder on loopback loads, and neither
    gets a request.
  - `mixed_content_on_a_secure_page`: every row of the mixed content table,
    through a loopback proxy, and the address bar before and after the form.
  - `a_secure_page_that_redirects_to_plain_http`: the downgrade with
    HTTPS-only mode off and on, and the site without a secure version.
- `window::https_only_tests` (also under `scripts/test-authority.sh`,
  through a loopback proxy that records every request): each way of
  opening a page listed under [HTTPS-only mode](#https-only-mode) shows the
  HTTPS page and sends no plain request, including an address on another
  port and a page opened at once after the mode was turned on;
  `a_site_without_a_secure_version_is_opened_over_http_only_after_a_question`
  holds the question, the plain page after it, the exceptions and the
  frame of a local page.
- `scripts/daily-smoke.py`, scenario `trusted_authority`: the real browser
  loads a page signed by a disposable authority through
  `scripts/test-authority.sh`; afterwards the system's TLS client refuses
  the same server and every file at the system trust locations is
  unchanged. Scenario `untrusted_certificate`: a self-signed certificate is
  refused on navigation and retry, and the server never gets a request.

## Limits

- The engine decides `blob:`, `data:` and `javascript:` targets. WebKit
  refuses top-level `data:` navigations by pages; this browser adds no rule
  of its own there.
- The application that opens an external link is chosen by the desktop, not
  by the browser.
