use crate::i18n::tr;
use crate::vault::{Durability, Store};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Table, TableLike, value};

const VERSION: i64 = 1;
const MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub search: SearchEngine,
    pub theme: Theme,
    pub restore_session: bool,
    /// Ask for a destination for every download instead of saving to the
    /// download directory.
    pub ask_download_location: bool,
    /// Underline misspelled words in text fields.
    pub spell_check: bool,
    /// Page zoom, in percent, for sites without a remembered level.
    pub default_zoom: u16,
    /// Block ads and trackers with the content filter lists.
    pub block_ads: bool,
    /// Load sites over HTTPS and ask before falling back to HTTP.
    pub https_only: bool,
    /// Refuse cookies from sites other than the one in the address bar.
    pub block_third_party_cookies: bool,
    /// WebKit's Intelligent Tracking Prevention.
    pub prevent_tracking: bool,
    /// Web Inspector and the Inspect Element menu item.
    pub developer_tools: bool,
    /// Where connections go: the system's proxy settings, straight to the
    /// site, or the proxy in [`ConfigStore::manual_proxy`].
    pub proxy: ProxyMode,
    /// How much room the sidebar and toolbar take.
    pub density: Density,
    /// The sidebar floats over the page and slides in when the pointer
    /// reaches the left edge of the window.
    pub auto_hide_sidebar: bool,
    /// The toolbar floats over the page and slides in when the pointer
    /// reaches the top edge of the window or the address bar is used.
    pub auto_hide_toolbar: bool,
    /// Which optional buttons the toolbar shows.
    pub toolbar: ToolbarButtons,
    /// How long a tab stays loaded while nobody looks at it.
    pub unload_tabs: UnloadDelay,
}

/// When a tab nobody looks at gives back its memory. Its page loads again,
/// with its back and forward list, when the tab is shown.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum UnloadDelay {
    /// Tabs stay loaded until they are closed or unloaded by hand.
    #[default]
    Never,
    Minutes15,
    Minutes30,
    Hour1,
    Hours2,
    Hours4,
}

impl UnloadDelay {
    pub const ALL: [Self; 6] = [
        Self::Never,
        Self::Minutes15,
        Self::Minutes30,
        Self::Hour1,
        Self::Hours2,
        Self::Hours4,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Minutes15 => "After 15 minutes",
            Self::Minutes30 => "After 30 minutes",
            Self::Hour1 => "After 1 hour",
            Self::Hours2 => "After 2 hours",
            Self::Hours4 => "After 4 hours",
        }
    }

    /// The idle time in minutes, as written in the configuration file;
    /// 0 means never.
    pub fn minutes(self) -> u32 {
        match self {
            Self::Never => 0,
            Self::Minutes15 => 15,
            Self::Minutes30 => 30,
            Self::Hour1 => 60,
            Self::Hours2 => 120,
            Self::Hours4 => 240,
        }
    }

    /// How long a tab may stay idle, or `None` when tabs stay loaded.
    pub fn duration(self) -> Option<std::time::Duration> {
        match self.minutes() {
            0 => None,
            minutes => Some(std::time::Duration::from_secs(u64::from(minutes) * 60)),
        }
    }
}

/// How much room the browser controls take.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    /// Roomy rows and controls, the original layout.
    #[default]
    Comfortable,
    /// Shorter rows and a lower toolbar.
    Compact,
    /// The smallest rows and controls that stay readable.
    UltraCompact,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Comfortable, Self::Compact, Self::UltraCompact];

    pub fn label(self) -> &'static str {
        match self {
            Self::Comfortable => "Comfortable",
            Self::Compact => "Compact",
            Self::UltraCompact => "Ultra Compact",
        }
    }

    /// The name in the configuration file and in style classes.
    pub fn key(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
            Self::UltraCompact => "ultra-compact",
        }
    }
}

/// The toolbar buttons people can hide. The address bar, the main menu and
/// the downloads button (while there are downloads) always show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarButtons {
    /// Back and Forward.
    pub navigation: bool,
    /// Reload, which becomes Stop while a page loads.
    pub reload: bool,
    /// The button that shows or hides the sidebar.
    pub sidebar: bool,
}

impl Default for ToolbarButtons {
    fn default() -> Self {
        Self {
            navigation: true,
            reload: true,
            sidebar: true,
        }
    }
}

/// The zoom presets, in percent, that the browser steps through.
pub const ZOOM_PERCENTS: [u16; 13] = [30, 50, 67, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

impl Default for Preferences {
    fn default() -> Self {
        Self {
            search: SearchEngine::default(),
            theme: Theme::default(),
            restore_session: true,
            ask_download_location: false,
            spell_check: true,
            default_zoom: 100,
            block_ads: true,
            https_only: false,
            block_third_party_cookies: true,
            prevent_tracking: true,
            developer_tools: true,
            proxy: ProxyMode::System,
            density: Density::Comfortable,
            auto_hide_sidebar: false,
            auto_hide_toolbar: false,
            toolbar: ToolbarButtons::default(),
            unload_tabs: UnloadDelay::Never,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ProxyMode {
    /// The desktop's proxy settings and environment.
    #[default]
    System,
    /// No proxy, whatever the system says.
    Direct,
    /// The proxy typed into Preferences.
    Manual,
}

impl ProxyMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Direct, Self::Manual];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System settings",
            Self::Direct => "No proxy",
            Self::Manual => "Manual",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Direct => "direct",
            Self::Manual => "manual",
        }
    }
}

/// The most hosts a manual proxy can be told to bypass.
pub const MAX_PROXY_EXCEPTIONS: usize = 64;

/// A proxy address and the hosts reached without it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ManualProxy {
    /// `scheme://host:port` with an `http`, `https`, `socks`, `socks4`,
    /// `socks4a` or `socks5` scheme; empty when none was entered.
    pub url: String,
    /// Host names, domain suffixes (`.example.org`, `*.example.org`) and
    /// addresses that connect directly.
    pub ignore: Vec<String>,
}

impl ManualProxy {
    /// Validates what the user typed: a proxy address and a list of hosts
    /// separated by commas or spaces.
    pub fn parse(url: &str, ignore: &str) -> Result<Self, &'static str> {
        let url = url.trim();
        if url.is_empty() {
            return Err("Enter the proxy address, such as http://proxy.example:8080.");
        }
        if url.len() > 2048 || url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
            return Err("The proxy address is not valid.");
        }
        let parsed = url::Url::parse(url).map_err(|_| "The proxy address is not valid.")?;
        if !matches!(
            parsed.scheme(),
            "http" | "https" | "socks" | "socks4" | "socks4a" | "socks5"
        ) {
            return Err("Use an http, https or socks proxy address.");
        }
        if parsed.host_str().is_none_or(str::is_empty) {
            return Err("The proxy address needs a host name.");
        }
        // The configuration is a plain text file: it must not hold a password.
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err("A proxy address with a user name or password is not supported.");
        }
        if parsed.path().len() > 1 || parsed.query().is_some() || parsed.fragment().is_some() {
            return Err("The proxy address must not have a path.");
        }
        let mut hosts: Vec<String> = Vec::new();
        for host in ignore.split([',', ' ', ';', '\n', '\t']) {
            let host = host.trim().to_ascii_lowercase();
            if host.is_empty() {
                continue;
            }
            let valid = host.len() <= 253
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".-*:[]/".contains(&byte));
            if !valid {
                return Err("The list of hosts without proxy has an invalid entry.");
            }
            if !hosts.contains(&host) {
                hosts.push(host);
            }
        }
        if hosts.len() > MAX_PROXY_EXCEPTIONS {
            return Err("The list of hosts without proxy is too long.");
        }
        Ok(Self {
            url: url.trim_end_matches('/').to_owned(),
            ignore: hosts,
        })
    }

    /// The exceptions as the user edits them.
    pub fn ignore_text(&self) -> String {
        self.ignore.join(", ")
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Brave,
    Google,
}

impl SearchEngine {
    pub const ALL: [Self; 3] = [Self::DuckDuckGo, Self::Brave, Self::Google];

    pub fn label(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Brave => "Brave Search",
            Self::Google => "Google",
        }
    }

    pub fn search_url(self, query: &str) -> String {
        let base = match self {
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::Brave => "https://search.brave.com/search",
            Self::Google => "https://www.google.com/search",
        };
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("q", query)
            .finish();
        format!("{base}?{query}")
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{path}: {source}")]
pub struct ConfigError {
    path: PathBuf,
    source: ConfigFailure,
}

#[derive(Debug, thiserror::Error)]
enum ConfigFailure {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{}", tr("could not read TOML at line {line}").replace("{line}", &.0.to_string()))]
    Syntax(usize),
    #[error("{}", tr("{table} must be a table").replace("{table}", &.0))]
    InvalidTable(&'static str),
    #[error("{}", tr("{setting} has an invalid or unsupported value").replace("{setting}", &format!("{}.{}", .0, .1)))]
    InvalidValue(&'static str, &'static str),
    #[error("{}", tr("configuration version is invalid or unsupported"))]
    Version,
    #[error("{}", tr("configuration exceeds 256 KiB"))]
    TooLarge,
    #[error(
        "{}",
        tr("configuration changed outside the browser. Restart to reload it before saving")
    )]
    Changed,
}

pub struct ConfigStore {
    store: Store,
    original: Option<Vec<u8>>,
    document: DocumentMut,
    current: Preferences,
    manual_proxy: ManualProxy,
}

#[derive(Debug)]
pub enum SaveOutcome {
    Durable,
    // The rename is visible, but the filesystem did not confirm crash durability.
    DirectorySyncFailed(io::Error),
}

impl ConfigStore {
    /// Opens the configuration in a file or in a profile's vault.
    pub fn open(store: impl Into<Store>) -> Result<Self, ConfigError> {
        let store = store.into();
        let result = (|| {
            let original = read_config(&store)?;
            let document = match original.as_deref() {
                Some(bytes) => parse(bytes)?,
                None => DocumentMut::new(),
            };
            let (current, manual_proxy) = validate(&document)?;
            Ok(Self {
                store: store.clone(),
                document,
                current,
                manual_proxy,
                original,
            })
        })();
        result.map_err(|source| ConfigError {
            path: PathBuf::from(store.describe()),
            source,
        })
    }

    pub fn current(&self) -> Preferences {
        self.current
    }

    /// The proxy used in [`ProxyMode::Manual`]. It is kept while another
    /// mode is selected, so switching back does not lose it.
    pub fn manual_proxy(&self) -> &ManualProxy {
        &self.manual_proxy
    }

    pub fn save(&mut self, preferences: Preferences) -> Result<SaveOutcome, ConfigError> {
        let manual = self.manual_proxy.clone();
        self.save_with_proxy(preferences, manual)
    }

    /// Saves the preferences together with a new manual proxy.
    pub fn save_with_proxy(
        &mut self,
        preferences: Preferences,
        manual: ManualProxy,
    ) -> Result<SaveOutcome, ConfigError> {
        self.save_inner(preferences, manual)
            .map_err(|source| ConfigError {
                path: PathBuf::from(self.store.describe()),
                source,
            })
    }

    fn save_inner(
        &mut self,
        preferences: Preferences,
        manual: ManualProxy,
    ) -> Result<SaveOutcome, ConfigFailure> {
        if preferences.proxy == ProxyMode::Manual && manual.url.is_empty() {
            return Err(ConfigFailure::InvalidValue("network", "proxy_url"));
        }
        let mut document = self.document.clone();
        document["version"] = value(VERSION);
        let search = ensure_table(&mut document, "general")?;
        search.insert("default_search_engine", value(preferences.search.label()));
        search.insert("restore_session", value(preferences.restore_session));
        search.insert("spell_check", value(preferences.spell_check));
        let appearance = ensure_table(&mut document, "appearance")?;
        appearance.insert("theme", value(preferences.theme.key()));
        appearance.insert("default_zoom", value(i64::from(preferences.default_zoom)));
        appearance.insert("density", value(preferences.density.key()));
        appearance.insert("auto_hide_sidebar", value(preferences.auto_hide_sidebar));
        appearance.insert("auto_hide_toolbar", value(preferences.auto_hide_toolbar));
        let toolbar = ensure_table(&mut document, "toolbar")?;
        toolbar.insert("navigation_buttons", value(preferences.toolbar.navigation));
        toolbar.insert("reload_button", value(preferences.toolbar.reload));
        toolbar.insert("sidebar_button", value(preferences.toolbar.sidebar));
        let tabs = ensure_table(&mut document, "tabs")?;
        tabs.insert(
            "unload_after_minutes",
            value(i64::from(preferences.unload_tabs.minutes())),
        );
        let downloads = ensure_table(&mut document, "downloads")?;
        downloads.insert("ask_location", value(preferences.ask_download_location));
        let privacy = ensure_table(&mut document, "privacy")?;
        privacy.insert("block_ads", value(preferences.block_ads));
        privacy.insert("https_only", value(preferences.https_only));
        privacy.insert(
            "block_third_party_cookies",
            value(preferences.block_third_party_cookies),
        );
        privacy.insert(
            "prevent_cross_site_tracking",
            value(preferences.prevent_tracking),
        );
        let advanced = ensure_table(&mut document, "advanced")?;
        advanced.insert("developer_tools", value(preferences.developer_tools));
        let network = ensure_table(&mut document, "network")?;
        network.insert("proxy", value(preferences.proxy.key()));
        network.insert("proxy_url", value(manual.url.as_str()));
        network.insert(
            "proxy_ignore",
            value(toml_edit::Array::from_iter(
                manual.ignore.iter().map(String::as_str),
            )),
        );

        let bytes = document.to_string().into_bytes();
        if bytes.len() > MAX_BYTES {
            return Err(ConfigFailure::TooLarge);
        }
        // Another program may have edited the file since it was read.
        if read_config(&self.store)? != self.original {
            return Err(ConfigFailure::Changed);
        }
        let durability = self.store.write(&bytes)?;
        self.current = preferences;
        self.manual_proxy = manual;
        self.document = document;
        self.original = Some(bytes);
        Ok(match durability {
            Durability::Durable => SaveOutcome::Durable,
            Durability::DirectorySyncFailed(error) => SaveOutcome::DirectorySyncFailed(error),
        })
    }
}

fn read_config(store: &Store) -> Result<Option<Vec<u8>>, ConfigFailure> {
    match store.read(MAX_BYTES) {
        Ok(bytes) => Ok(bytes),
        Err(error)
            if error.kind() == io::ErrorKind::InvalidData
                && error.to_string() == tr("file is too large") =>
        {
            Err(ConfigFailure::TooLarge)
        }
        Err(error) => Err(error.into()),
    }
}

fn parse(bytes: &[u8]) -> Result<DocumentMut, ConfigFailure> {
    fn line(bytes: &[u8], position: usize) -> usize {
        1 + bytes
            .iter()
            .take(position)
            .filter(|&&byte| byte == b'\n')
            .count()
    }

    let contents = std::str::from_utf8(bytes)
        .map_err(|error| ConfigFailure::Syntax(line(bytes, error.valid_up_to())))?;
    contents.parse().map_err(|error: toml_edit::TomlError| {
        ConfigFailure::Syntax(line(bytes, error.span().map_or(0, |span| span.start)))
    })
}

fn validate(document: &DocumentMut) -> Result<(Preferences, ManualProxy), ConfigFailure> {
    if let Some(item) = document.get("version")
        && !matches!(item.as_integer(), Some(0 | VERSION))
    {
        return Err(ConfigFailure::Version);
    }
    let search = read_setting(document, "general", "default_search_engine", |key| {
        SearchEngine::ALL
            .into_iter()
            .find(|engine| engine.label() == key)
    })?;
    let theme = read_setting(document, "appearance", "theme", |key| {
        Theme::ALL.into_iter().find(|theme| theme.key() == key)
    })?;
    let restore_session = read_bool(document, "general", "restore_session")?.unwrap_or(true);
    let ask_download_location = read_bool(document, "downloads", "ask_location")?.unwrap_or(false);
    let defaults = Preferences::default();
    let flag = |table, key, default: bool| -> Result<bool, ConfigFailure> {
        Ok(read_bool(document, table, key)?.unwrap_or(default))
    };
    let default_zoom = match document
        .get("appearance")
        .and_then(toml_edit::Item::as_table_like)
        .and_then(|table| table.get("default_zoom"))
    {
        None => defaults.default_zoom,
        Some(item) => item
            .as_integer()
            .and_then(|percent| u16::try_from(percent).ok())
            .filter(|percent| ZOOM_PERCENTS.contains(percent))
            .ok_or(ConfigFailure::InvalidValue("appearance", "default_zoom"))?,
    };
    let density = read_setting(document, "appearance", "density", |key| {
        Density::ALL
            .into_iter()
            .find(|density| density.key() == key)
    })?;
    let unload_tabs = match document
        .get("tabs")
        .map(|item| {
            item.as_table_like()
                .ok_or(ConfigFailure::InvalidTable("tabs"))
        })
        .transpose()?
        .and_then(|table| table.get("unload_after_minutes"))
    {
        None => UnloadDelay::Never,
        Some(item) => item
            .as_integer()
            .and_then(|minutes| {
                UnloadDelay::ALL
                    .into_iter()
                    .find(|delay| i64::from(delay.minutes()) == minutes)
            })
            .ok_or(ConfigFailure::InvalidValue("tabs", "unload_after_minutes"))?,
    };
    let proxy = read_setting(document, "network", "proxy", |key| {
        ProxyMode::ALL.into_iter().find(|mode| mode.key() == key)
    })?;
    let network = document
        .get("network")
        .and_then(toml_edit::Item::as_table_like);
    let proxy_url = match network.and_then(|table| table.get("proxy_url")) {
        None => "",
        Some(item) => item
            .as_str()
            .ok_or(ConfigFailure::InvalidValue("network", "proxy_url"))?,
    };
    let proxy_ignore = match network.and_then(|table| table.get("proxy_ignore")) {
        None => String::new(),
        Some(item) => item
            .as_array()
            .and_then(|hosts| {
                hosts
                    .iter()
                    .map(toml_edit::Value::as_str)
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or(ConfigFailure::InvalidValue("network", "proxy_ignore"))?
            .join(","),
    };
    let manual_proxy = if proxy_url.trim().is_empty() {
        if proxy == ProxyMode::Manual {
            return Err(ConfigFailure::InvalidValue("network", "proxy_url"));
        }
        ManualProxy::default()
    } else {
        ManualProxy::parse(proxy_url, &proxy_ignore)
            .map_err(|_| ConfigFailure::InvalidValue("network", "proxy_url"))?
    };
    let preferences = Preferences {
        search,
        theme,
        restore_session,
        ask_download_location,
        spell_check: flag("general", "spell_check", defaults.spell_check)?,
        default_zoom,
        block_ads: flag("privacy", "block_ads", defaults.block_ads)?,
        https_only: flag("privacy", "https_only", defaults.https_only)?,
        block_third_party_cookies: flag(
            "privacy",
            "block_third_party_cookies",
            defaults.block_third_party_cookies,
        )?,
        prevent_tracking: flag(
            "privacy",
            "prevent_cross_site_tracking",
            defaults.prevent_tracking,
        )?,
        developer_tools: flag("advanced", "developer_tools", defaults.developer_tools)?,
        proxy,
        density,
        auto_hide_sidebar: flag("appearance", "auto_hide_sidebar", false)?,
        auto_hide_toolbar: flag("appearance", "auto_hide_toolbar", false)?,
        toolbar: ToolbarButtons {
            navigation: flag("toolbar", "navigation_buttons", true)?,
            reload: flag("toolbar", "reload_button", true)?,
            sidebar: flag("toolbar", "sidebar_button", true)?,
        },
        unload_tabs,
    };
    Ok((preferences, manual_proxy))
}

fn read_bool(
    document: &DocumentMut,
    table: &'static str,
    key: &'static str,
) -> Result<Option<bool>, ConfigFailure> {
    let Some(item) = document.get(table) else {
        return Ok(None);
    };
    item.as_table_like()
        .ok_or(ConfigFailure::InvalidTable(table))?
        .get(key)
        .map(|item| {
            item.as_bool()
                .ok_or(ConfigFailure::InvalidValue(table, key))
        })
        .transpose()
}

fn read_setting<T: Default>(
    document: &DocumentMut,
    section: &'static str,
    field: &'static str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, ConfigFailure> {
    let Some(item) = document.get(section) else {
        return Ok(T::default());
    };
    let table = item
        .as_table_like()
        .ok_or(ConfigFailure::InvalidTable(section))?;
    let Some(item) = table.get(field) else {
        return Ok(T::default());
    };
    item.as_str()
        .and_then(parse)
        .ok_or(ConfigFailure::InvalidValue(section, field))
}

fn ensure_table<'a>(
    document: &'a mut DocumentMut,
    name: &'static str,
) -> Result<&'a mut dyn TableLike, ConfigFailure> {
    document
        .entry(name)
        .or_insert(Table::new().into())
        .as_table_like_mut()
        .ok_or(ConfigFailure::InvalidTable(name))
}

pub(crate) fn stage(parent: &Path, prefix: &str, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let mut temp = tempfile::Builder::new()
        .prefix(prefix)
        .tempfile_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn upgrades_partial_legacy_config_and_preserves_unknown_fields_and_comments() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        fs::write(
            &path,
            "# Browser profile\n[general]\nrestore_session = true\n\n[privacy]\nblock_ads = true\n",
        )
        .unwrap();
        let mut store = ConfigStore::open(path.clone()).unwrap();
        assert_eq!(store.current(), Preferences::default());
        let next = Preferences {
            search: SearchEngine::Brave,
            theme: Theme::Light,
            ..Preferences::default()
        };
        assert!(matches!(store.save(next).unwrap(), SaveOutcome::Durable));
        let text = fs::read_to_string(&path).unwrap();
        for expected in [
            "version = 1",
            "# Browser profile",
            "restore_session = true",
            "block_ads = true",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(ConfigStore::open(path).unwrap().current(), next);
    }

    #[test]
    fn malformed_invalid_future_and_oversized_config_remain_untouched() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        let oversized = vec![b' '; MAX_BYTES + 1];
        for original in [
            b"[general\n".as_slice(),
            b"version = 2",
            b"version = '1'",
            b"[appearance]\ntheme = 3",
            b"general = 'broken'",
            b"[general]\ndefault_search_engine = 'unsupported'",
            &oversized,
        ] {
            fs::write(&path, original).unwrap();
            assert!(ConfigStore::open(path.clone()).is_err());
            assert_eq!(fs::read(&path).unwrap(), original);
        }
    }

    #[test]
    fn read_config_rejects_invalid_utf8_and_non_regular_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, [0xff, 0xfe, 0xfd]).unwrap();
        assert!(ConfigStore::open(path.clone()).is_err());
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(ConfigStore::open(path.clone()).is_err());
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, b"version = 1").unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o000);
        std::fs::set_permissions(&path, perms.clone()).unwrap();
        let result = ConfigStore::open(path.clone());
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o644);
        std::fs::set_permissions(&path, perms).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn save_rejects_missing_parent_and_oversized_documents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut store = ConfigStore::open(path).unwrap();
        store.document["padding"] = value("x".repeat(MAX_BYTES));
        assert!(matches!(
            store.save(Preferences::default()),
            Err(ConfigError {
                source: ConfigFailure::TooLarge,
                ..
            })
        ));

        let mut root_store = ConfigStore {
            store: Store::from(PathBuf::from("/")),
            original: None,
            document: DocumentMut::new(),
            current: Preferences::default(),
            manual_proxy: ManualProxy::default(),
        };
        assert!(root_store.save(Preferences::default()).is_err());
    }

    #[test]
    fn interrupted_save_and_external_edits_keep_the_original_and_effective_values() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        let mut store = ConfigStore::open(path.clone()).unwrap();
        store.save(Preferences::default()).unwrap();

        let bytes = fs::read(&path).unwrap();
        let staged = stage(profile.path(), ".config-", b"[appearance]\ntheme = 'dark'").unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        drop(staged);
        assert_eq!(
            ConfigStore::open(path.clone()).unwrap().current(),
            Preferences::default()
        );

        let edited = b"[appearance]\ntheme = 'light'";
        fs::write(&path, edited).unwrap();
        let requested = Preferences {
            theme: Theme::Dark,
            ..Preferences::default()
        };
        assert!(matches!(
            store.save(requested),
            Err(ConfigError {
                source: ConfigFailure::Changed,
                ..
            })
        ));
        assert_eq!(store.current(), Preferences::default());
        assert_eq!(fs::read(&path).unwrap(), edited);
        assert_eq!(
            ConfigStore::open(path).unwrap().current().theme,
            Theme::Light
        );
    }

    #[test]
    fn download_location_preference_round_trips_and_rejects_bad_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut store = ConfigStore::open(path.clone()).unwrap();
        assert!(!store.current().ask_download_location);
        store
            .save(Preferences {
                ask_download_location: true,
                ..store.current()
            })
            .unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("ask_location = true")
        );
        assert!(
            ConfigStore::open(path.clone())
                .unwrap()
                .current()
                .ask_download_location
        );
        std::fs::write(&path, "version = 1\n[downloads]\nask_location = \"yes\"\n").unwrap();
        assert!(ConfigStore::open(path).is_err());
    }

    #[test]
    fn privacy_zoom_and_advanced_settings_round_trip_and_reject_bad_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut store = ConfigStore::open(path.clone()).unwrap();
        let next = Preferences {
            spell_check: false,
            default_zoom: 125,
            block_ads: false,
            https_only: true,
            block_third_party_cookies: false,
            prevent_tracking: false,
            developer_tools: false,
            ..store.current()
        };
        store.save(next).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        for expected in [
            "spell_check = false",
            "default_zoom = 125",
            "[privacy]",
            "https_only = true",
            "prevent_cross_site_tracking = false",
            "[advanced]",
            "developer_tools = false",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert_eq!(ConfigStore::open(path.clone()).unwrap().current(), next);
        for invalid in [
            "[appearance]\ndefault_zoom = 120",
            "[appearance]\ndefault_zoom = -100",
            "[appearance]\ndefault_zoom = '100'",
            "[privacy]\nhttps_only = 'yes'",
            "[advanced]\ndeveloper_tools = 1",
            "privacy = true",
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(ConfigStore::open(path.clone()).is_err(), "{invalid}");
        }
    }

    #[test]
    fn tab_unloading_round_trips_and_rejects_unknown_delays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "[general]\nrestore_session = true\n").unwrap();
        let mut store = ConfigStore::open(path.clone()).unwrap();
        // Tabs stay loaded unless the person asks for unloading.
        assert_eq!(store.current().unload_tabs, UnloadDelay::Never);
        assert_eq!(UnloadDelay::Never.duration(), None);
        for delay in UnloadDelay::ALL {
            let next = Preferences {
                unload_tabs: delay,
                ..store.current()
            };
            store.save(next).unwrap();
            assert_eq!(
                ConfigStore::open(path.clone())
                    .unwrap()
                    .current()
                    .unload_tabs,
                delay
            );
            let text = fs::read_to_string(&path).unwrap();
            assert!(
                text.contains(&format!("unload_after_minutes = {}", delay.minutes())),
                "{text}"
            );
        }
        assert_eq!(
            UnloadDelay::Hour1.duration(),
            Some(std::time::Duration::from_secs(3600))
        );
        assert!(
            UnloadDelay::ALL
                .iter()
                .all(|delay| !delay.label().is_empty())
        );
        for invalid in [
            "[tabs]\nunload_after_minutes = 7",
            "[tabs]\nunload_after_minutes = -15",
            "[tabs]\nunload_after_minutes = '60'",
            "tabs = 60",
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(ConfigStore::open(path.clone()).is_err(), "{invalid}");
        }
    }

    #[test]
    fn layout_settings_round_trip_and_reject_bad_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        // Files written before these settings existed keep today's layout.
        fs::write(&path, "[appearance]\ntheme = 'dark'\n").unwrap();
        let mut store = ConfigStore::open(path.clone()).unwrap();
        let current = store.current();
        assert_eq!(current.density, Density::Comfortable);
        assert!(!current.auto_hide_sidebar && !current.auto_hide_toolbar);
        assert_eq!(current.toolbar, ToolbarButtons::default());
        for density in Density::ALL {
            let next = Preferences {
                density,
                auto_hide_sidebar: true,
                auto_hide_toolbar: density == Density::UltraCompact,
                toolbar: ToolbarButtons {
                    navigation: false,
                    reload: density != Density::Compact,
                    sidebar: false,
                },
                ..current
            };
            store.save(next).unwrap();
            assert_eq!(ConfigStore::open(path.clone()).unwrap().current(), next);
        }
        let text = fs::read_to_string(&path).unwrap();
        for expected in [
            "theme = \"dark\"",
            "density = \"ultra-compact\"",
            "auto_hide_sidebar = true",
            "auto_hide_toolbar = true",
            "[toolbar]",
            "navigation_buttons = false",
            "reload_button = true",
            "sidebar_button = false",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        for invalid in [
            "[appearance]\ndensity = 'tiny'",
            "[appearance]\ndensity = 1",
            "[appearance]\nauto_hide_sidebar = 'yes'",
            "[toolbar]\nreload_button = 0",
            "toolbar = true",
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(ConfigStore::open(path.clone()).is_err(), "{invalid}");
        }
        assert_eq!(Density::UltraCompact.label(), "Ultra Compact");
        assert_eq!(Density::Compact.key(), "compact");
    }

    #[test]
    fn search_terms_form_one_parameter_for_each_provider() {
        for engine in SearchEngine::ALL {
            let query = "férias & café + ?";
            let uri = url::Url::parse(&engine.search_url(query)).unwrap();
            assert_eq!(uri.scheme(), "https");
            assert_eq!(
                uri.query_pairs().collect::<Vec<_>>(),
                [("q".into(), query.into())]
            );
        }
    }

    #[test]
    fn engine_and_theme_labels_are_shown_in_the_product() {
        for engine in SearchEngine::ALL {
            let uri = url::Url::parse(&engine.search_url("query")).unwrap();
            assert_eq!(uri.scheme(), "https");
            assert!(!engine.label().is_empty());
        }
        assert_eq!(SearchEngine::DuckDuckGo.label(), "DuckDuckGo");
        assert_eq!(SearchEngine::Brave.label(), "Brave Search");
        assert_eq!(SearchEngine::Google.label(), "Google");
        assert_eq!(Theme::System.label(), "System");
        assert_eq!(Theme::Light.label(), "Light");
        assert_eq!(Theme::Dark.label(), "Dark");
    }

    #[test]
    fn rejects_invalid_utf8_and_non_regular_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(matches!(
            ConfigStore::open(path.clone()),
            Err(ConfigError {
                source: ConfigFailure::Syntax(_),
                ..
            })
        ));

        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(ConfigStore::open(path).is_err());
    }

    #[test]
    fn rejects_unreadable_config_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "version = 1").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        let result = ConfigStore::open(path.clone());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn save_rejects_oversized_serialized_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let filler = "a".repeat(MAX_BYTES - 64);
        fs::write(&path, format!("version = 1\n[extra]\nbig = \"{filler}\"\n")).unwrap();
        let mut store = ConfigStore::open(path.clone()).unwrap();
        let err = store.save(Preferences::default()).unwrap_err();
        assert!(matches!(err.source, ConfigFailure::TooLarge));
    }

    #[test]
    fn manual_proxy_addresses_are_validated_before_they_are_stored() {
        let proxy = ManualProxy::parse(
            "  http://Proxy.Example.test:8080/ ",
            "localhost, 127.0.0.1;*.Intranet.test .lan\n10.0.0.0/8 localhost",
        )
        .unwrap();
        assert_eq!(proxy.url, "http://Proxy.Example.test:8080");
        assert_eq!(
            proxy.ignore,
            [
                "localhost",
                "127.0.0.1",
                "*.intranet.test",
                ".lan",
                "10.0.0.0/8"
            ]
        );
        assert_eq!(
            proxy.ignore_text(),
            "localhost, 127.0.0.1, *.intranet.test, .lan, 10.0.0.0/8"
        );
        for scheme in ["https", "socks", "socks4", "socks4a", "socks5"] {
            let url = format!("{scheme}://127.0.0.1:1080");
            assert_eq!(ManualProxy::parse(&url, "").unwrap().url, url);
        }
        for (url, ignore, reason) in [
            ("", "", "Enter the proxy address"),
            ("proxy.example.test:8080", "", "Use an http, https or socks"),
            (
                "ftp://proxy.example.test",
                "",
                "Use an http, https or socks",
            ),
            ("http://", "", "not valid"),
            ("http://proxy example.test", "", "not valid"),
            (
                "http://user:secret@proxy.example.test",
                "",
                "user name or password",
            ),
            (
                "http://user@proxy.example.test",
                "",
                "user name or password",
            ),
            ("http://proxy.example.test/path", "", "must not have a path"),
            ("http://proxy.example.test/?q=1", "", "must not have a path"),
            ("http://proxy.example.test", "bad host!", "invalid entry"),
        ] {
            let error = ManualProxy::parse(url, ignore).unwrap_err();
            assert!(error.contains(reason), "{url:?}: {error}");
        }
        let many: Vec<String> = (0..=MAX_PROXY_EXCEPTIONS)
            .map(|index| format!("host{index}.test"))
            .collect();
        assert!(
            ManualProxy::parse("http://p.test", &many.join(","))
                .unwrap_err()
                .contains("too long")
        );
        assert_eq!(
            ProxyMode::ALL.map(ProxyMode::label),
            ["System settings", "No proxy", "Manual"]
        );
    }

    #[test]
    fn proxy_settings_persist_and_survive_a_change_of_mode() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        let mut store = ConfigStore::open(path.clone()).unwrap();
        assert_eq!(store.current().proxy, ProxyMode::System);
        assert_eq!(store.manual_proxy(), &ManualProxy::default());

        // Manual mode needs an address.
        let manual = Preferences {
            proxy: ProxyMode::Manual,
            ..Preferences::default()
        };
        assert!(store.save(manual).is_err());
        assert_eq!(store.current().proxy, ProxyMode::System);

        let proxy = ManualProxy::parse("socks5://127.0.0.1:1080", "localhost,.lan").unwrap();
        store.save_with_proxy(manual, proxy.clone()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("proxy = \"manual\""), "{text}");
        assert!(
            text.contains("proxy_url = \"socks5://127.0.0.1:1080\""),
            "{text}"
        );
        assert!(
            text.contains("proxy_ignore = [\"localhost\", \".lan\"]"),
            "{text}"
        );

        // Another mode keeps the address for later.
        let mut store = ConfigStore::open(path.clone()).unwrap();
        assert_eq!(store.current().proxy, ProxyMode::Manual);
        assert_eq!(store.manual_proxy(), &proxy);
        store
            .save(Preferences {
                proxy: ProxyMode::Direct,
                ..Preferences::default()
            })
            .unwrap();
        let store = ConfigStore::open(path).unwrap();
        assert_eq!(store.current().proxy, ProxyMode::Direct);
        assert_eq!(store.manual_proxy(), &proxy);
    }

    #[test]
    fn invalid_proxy_configuration_is_rejected_when_read() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join("config.toml");
        for (contents, field) in [
            ("[network]\nproxy = \"tor\"\n", "network.proxy "),
            ("[network]\nproxy = \"manual\"\n", "network.proxy_url"),
            (
                "[network]\nproxy = \"manual\"\nproxy_url = \"  \"\n",
                "network.proxy_url",
            ),
            ("[network]\nproxy_url = 8080\n", "network.proxy_url"),
            (
                "[network]\nproxy_url = \"http://u:p@proxy.test\"\n",
                "network.proxy_url",
            ),
            (
                "[network]\nproxy_url = \"http://proxy.test\"\nproxy_ignore = \"localhost\"\n",
                "network.proxy_ignore",
            ),
            (
                "[network]\nproxy_url = \"http://proxy.test\"\nproxy_ignore = [1]\n",
                "network.proxy_ignore",
            ),
            ("network = 5\n", "network must be a table"),
        ] {
            fs::write(&path, contents).unwrap();
            let error = ConfigStore::open(path.clone())
                .err()
                .expect(contents)
                .to_string();
            assert!(error.contains(field), "{contents:?}: {error}");
        }
        // A stored address without the manual mode is fine.
        fs::write(&path, "[network]\nproxy_url = \"http://proxy.test:3128\"\n").unwrap();
        let store = ConfigStore::open(path).unwrap();
        assert_eq!(store.current().proxy, ProxyMode::System);
        assert_eq!(store.manual_proxy().url, "http://proxy.test:3128");
    }
}
