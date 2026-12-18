# 0003 — Interface language

Proposed on 2026-12-18 for UI-06.1.

Bitter Browser starts in US English. Preferences › Appearance › Language
writes the locale to the application configuration directory. The next
process reads it before starting GTK. All profiles use the same language
because GTK and libadwaita read gettext settings for the whole process.
This preference does not change the desktop locale or the spelling settings.

## Application text

Use English source strings as keys. Keep the identifiers for actions,
shortcuts, internal addresses and stored values independent of translations.
Pass visible text through `crate::i18n::tr`. Escape translated text at the
HTML or markup boundary. Substitute user data after looking up the template.
Keep the English text when a translation is missing or empty.

The executable embeds the JSON catalog. No network access or credentials
are needed at runtime. GTK and libadwaita use the gettext catalogs supplied
by the system or Flatpak runtime. The desktop file and AppStream metadata
include separate pt_BR entries selected by the desktop locale. Update these
alongside the application catalog. JSON does not generate a gettext template.

## Updating translations

The private [Crowdin project](https://crowdin.com/project/bitter-browser)
uses `en-US` as its source and `pt-BR` as its first translation. The
project ID in `crowdin.yml` is specific to Bitter Browser. Set
`CROWDIN_PERSONAL_TOKEN` in the environment and run from the repository root.

```sh
crowdin upload sources --config crowdin.yml
crowdin download --config crowdin.yml --language pt-BR
git diff -- locales
python3 scripts/check-locales.py
scripts/headless-session.sh -- cargo test -p bitter-ui --locked catalogs_have_the_same_keys
```

Review placeholders, untranslated entries, accessibility names and layouts
before shipping. The initial translation import used `crowdin upload
translations`. Avoid repeating the import over translators' work.
Crowdin's percentage covers only strings already in the source file.
Also check `qaIssuesStatus` per translation. An approved translation can
still carry a warning even when the project summary reports zero failures.
Use the project dictionary for valid technical vocabulary. Keep numeric
shortcuts, placeholders and punctuation in sync with the English key.
Machine-readable protocol values, traces and site content stay unchanged.
Adding a language requires its catalog, its gettext locale in startup code,
a selector entry, a lookup in `i18n.rs` and tests.

## Desktop check

Use a disposable profile and isolated configuration. Switch languages,
quit the whole application, then reopen it. Check the menu, command search,
History, Bookmarks, Profiles, and the issue link in About. Verify that
switching back to English persists. Repeat on the installed package.

## Installed package check

The Packages workflow installs the Debian package on Ubuntu and runs
`scripts/headless-session.sh -- python3 scripts/check-installed-locale.py`.
The test reads the installed desktop entry and AppStream metadata. It
opens the same temporary profile in Portuguese and then English, checking
a GTK button and a WebKit heading through AT-SPI after each launch.
Pass a prefix instead of the default `/usr` to test a staged installation.
