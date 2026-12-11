//! What a new tab shows: the browser's own page with a grid of sites, or a
//! web address the person chose.
//!
//! The grid starts as the most visited sites. Removing one hides it; moving,
//! adding or renaming one makes the grid the person's own list, which no
//! longer follows the history.

use crate::records::{invalid, load, save};
use crate::vault::Store;
use serde::{Deserialize, Serialize};
use std::io;

const VERSION: u32 = 1;
/// The most sites in the grid.
pub const MAX_SITES: usize = 12;
/// The most sites hidden from the most visited.
pub const MAX_HIDDEN: usize = 200;
const MAX_ADDRESS_CHARS: usize = 2048;
const MAX_TITLE_CHARS: usize = 120;

/// A site of the grid.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Site {
    pub url: String,
    pub title: String,
}

/// What a new tab opens.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "kind", content = "url")]
pub enum StartPage {
    /// The browser's page, with the grid of sites.
    #[default]
    Builtin,
    /// A web address, such as a search engine.
    Address(String),
}

#[derive(Default, Deserialize, Serialize)]
struct Data {
    #[serde(default)]
    page: StartPage,
    /// The person's own grid; `None` while it follows the history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sites: Option<Vec<Site>>,
    /// Sites removed from the most visited, by address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden: Vec<String>,
}

/// The new tab settings of a profile.
#[derive(Debug, Default)]
pub struct NewTabPage {
    store: Store,
    page: StartPage,
    sites: Option<Vec<Site>>,
    hidden: Vec<String>,
}

impl NewTabPage {
    /// Opens the document; an unreadable one is reported, and the browser's
    /// page with the most visited sites is used until the next change.
    pub fn open(store: impl Into<Store>) -> (Self, Option<io::Error>) {
        let store = store.into();
        let (data, error) = match load::<Data>(&store, VERSION) {
            Ok(data) => (data, None),
            Err(error) => (Data::default(), Some(error)),
        };
        let page = match data.page {
            StartPage::Address(url) if !web_address(&url) => StartPage::Builtin,
            page => page,
        };
        let sites = data.sites.map(|sites| {
            sites
                .into_iter()
                .filter(|site| web_address(&site.url))
                .map(|site| Site {
                    title: clean_title(&site.title),
                    url: site.url,
                })
                .take(MAX_SITES)
                .collect()
        });
        let hidden = data
            .hidden
            .into_iter()
            .filter(|url| url.chars().count() <= MAX_ADDRESS_CHARS)
            .take(MAX_HIDDEN)
            .collect();
        (
            Self {
                store,
                page,
                sites,
                hidden,
            },
            error,
        )
    }

    pub fn page(&self) -> &StartPage {
        &self.page
    }

    /// The address a new tab opens instead of the browser's page.
    pub fn address(&self) -> Option<&str> {
        match &self.page {
            StartPage::Builtin => None,
            StartPage::Address(url) => Some(url),
        }
    }

    pub fn set_page(&mut self, page: StartPage) -> io::Result<()> {
        if let StartPage::Address(url) = &page
            && !web_address(url)
        {
            return Err(invalid("a start page must be an http or https address"));
        }
        let previous = std::mem::replace(&mut self.page, page);
        self.write().inspect_err(|_| self.page = previous.clone())
    }

    /// Whether the grid is the person's own list.
    pub fn customized(&self) -> bool {
        self.sites.is_some()
    }

    /// The sites of the grid: the person's own list, or the most visited
    /// sites of `frequent` that were not removed.
    pub fn sites(&self, frequent: &[Site]) -> Vec<Site> {
        match &self.sites {
            Some(sites) => sites.clone(),
            None => frequent
                .iter()
                .filter(|site| web_address(&site.url) && !self.hidden.contains(&site.url))
                .take(MAX_SITES)
                .cloned()
                .collect(),
        }
    }

    /// Takes a site out of the grid. From the most visited, it is hidden so
    /// it does not come back.
    pub fn remove(&mut self, url: &str, frequent: &[Site]) -> io::Result<()> {
        self.change(frequent, |sites, hidden| {
            sites.retain(|site| site.url != url);
            if !hidden.iter().any(|known| known == url) {
                hidden.insert(0, url.to_owned());
                hidden.truncate(MAX_HIDDEN);
            }
            Ok(())
        })
    }

    /// Moves a site to `index` of the grid.
    pub fn move_to(&mut self, url: &str, index: usize, frequent: &[Site]) -> io::Result<()> {
        self.edit(frequent, |sites| {
            let from = sites
                .iter()
                .position(|site| site.url == url)
                .ok_or_else(|| invalid("the site is not in the grid"))?;
            let site = sites.remove(from);
            sites.insert(index.min(sites.len()), site);
            Ok(())
        })
    }

    /// Adds a site at the end of the grid, or renames it when it is there.
    pub fn add(&mut self, site: Site, frequent: &[Site]) -> io::Result<()> {
        if !web_address(&site.url) {
            return Err(invalid("a site must have an http or https address"));
        }
        let site = Site {
            title: clean_title(&site.title),
            url: site.url,
        };
        self.edit(frequent, |sites| {
            if let Some(known) = sites.iter_mut().find(|known| known.url == site.url) {
                known.title = site.title;
                return Ok(());
            }
            if sites.len() >= MAX_SITES {
                return Err(invalid("the grid is full"));
            }
            sites.push(site);
            Ok(())
        })
    }

    /// Changes the address and name of a site of the grid, in its place.
    pub fn replace(&mut self, url: &str, site: Site, frequent: &[Site]) -> io::Result<()> {
        if !web_address(&site.url) {
            return Err(invalid("a site must have an http or https address"));
        }
        let site = Site {
            title: clean_title(&site.title),
            url: site.url,
        };
        self.edit(frequent, |sites| {
            if site.url != url && sites.iter().any(|known| known.url == site.url) {
                return Err(invalid("that site is already in the grid"));
            }
            let known = sites
                .iter_mut()
                .find(|known| known.url == url)
                .ok_or_else(|| invalid("the site is not in the grid"))?;
            *known = site;
            Ok(())
        })
    }

    /// Lets the grid follow the history again, with no site hidden.
    pub fn reset_sites(&mut self) -> io::Result<()> {
        let sites = self.sites.take();
        let hidden = std::mem::take(&mut self.hidden);
        self.write().inspect_err(|_| {
            self.sites = sites.clone();
            self.hidden = hidden.clone();
        })
    }

    /// Changes the grid as the person sees it, which then becomes their own.
    fn edit(
        &mut self,
        frequent: &[Site],
        change: impl FnOnce(&mut Vec<Site>) -> io::Result<()>,
    ) -> io::Result<()> {
        self.change(frequent, |sites, _| change(sites))
    }

    fn change(
        &mut self,
        frequent: &[Site],
        change: impl FnOnce(&mut Vec<Site>, &mut Vec<String>) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut sites = self.sites(frequent);
        let mut hidden = self.hidden.clone();
        change(&mut sites, &mut hidden)?;
        // Removing a site from the most visited only hides it; anything
        // else makes the list the person's own.
        let own = self.sites.is_some() || hidden == self.hidden;
        let previous = (self.sites.clone(), self.hidden.clone());
        if own {
            self.sites = Some(sites);
        }
        self.hidden = hidden;
        self.write()
            .inspect_err(|_| (self.sites, self.hidden) = previous.clone())
    }

    fn write(&self) -> io::Result<()> {
        save(
            &self.store,
            VERSION,
            &Data {
                page: self.page.clone(),
                sites: self.sites.clone(),
                hidden: self.hidden.clone(),
            },
        )
    }
}

/// Whether `url` is an http or https address a new tab may open.
pub fn web_address(url: &str) -> bool {
    url.chars().count() <= MAX_ADDRESS_CHARS
        && url::Url::parse(url)
            .is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https") && parsed.has_host())
}

fn clean_title(title: &str) -> String {
    title
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_TITLE_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(url: &str, title: &str) -> Site {
        Site {
            url: url.into(),
            title: title.into(),
        }
    }

    fn frequent() -> Vec<Site> {
        vec![
            site("https://a.test/", "A"),
            site("https://b.test/", "B"),
            site("https://c.test/", "C"),
        ]
    }

    fn urls(sites: &[Site]) -> Vec<&str> {
        sites.iter().map(|site| site.url.as_str()).collect()
    }

    fn open(dir: &tempfile::TempDir) -> NewTabPage {
        let (page, error) = NewTabPage::open(Store::File(dir.path().join("new-tab.json")));
        assert!(error.is_none(), "{error:?}");
        page
    }

    #[test]
    fn the_grid_follows_the_history_until_it_is_rearranged() {
        let dir = tempfile::tempdir().unwrap();
        let mut page = open(&dir);
        assert!(!page.customized());
        assert_eq!(
            urls(&page.sites(&frequent())),
            ["https://a.test/", "https://b.test/", "https://c.test/"]
        );
        // Removing hides a site of the most visited, and the grid still
        // follows the history.
        page.remove("https://b.test/", &frequent()).unwrap();
        assert!(!page.customized());
        let more = [frequent(), vec![site("https://d.test/", "D")]].concat();
        assert_eq!(
            urls(&page.sites(&more)),
            ["https://a.test/", "https://c.test/", "https://d.test/"]
        );
        // Moving makes the grid the person's own, kept after a restart.
        page.move_to("https://c.test/", 0, &more).unwrap();
        assert!(page.customized());
        let page = open(&dir);
        assert_eq!(
            urls(&page.sites(&[])),
            ["https://c.test/", "https://a.test/", "https://d.test/"]
        );
    }

    #[test]
    fn sites_are_added_renamed_replaced_removed_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        let mut page = open(&dir);
        page.add(site("https://github.com/", "  GitHub\n"), &frequent())
            .unwrap();
        assert_eq!(
            page.sites(&[]).last(),
            Some(&site("https://github.com/", "GitHub"))
        );
        page.add(site("https://github.com/", "Code"), &[]).unwrap();
        assert_eq!(page.sites(&[]).len(), 4);
        assert_eq!(page.sites(&[]).last().unwrap().title, "Code");
        page.replace("https://a.test/", site("https://e.test/", "E"), &[])
            .unwrap();
        assert_eq!(page.sites(&[])[0], site("https://e.test/", "E"));
        assert!(
            page.replace("https://e.test/", site("https://github.com/", "X"), &[])
                .is_err()
        );
        page.remove("https://e.test/", &[]).unwrap();
        assert_eq!(
            urls(&page.sites(&[])),
            ["https://b.test/", "https://c.test/", "https://github.com/"]
        );
        page.reset_sites().unwrap();
        assert!(!page.customized());
        assert_eq!(page.sites(&frequent()).len(), 3);
    }

    #[test]
    fn only_web_addresses_are_kept_and_the_grid_has_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut page = open(&dir);
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "bitter://history",
            "https://",
        ] {
            assert!(page.add(site(url, "x"), &[]).is_err(), "{url}");
            assert!(
                page.set_page(StartPage::Address(url.into())).is_err(),
                "{url}"
            );
        }
        for index in 0..MAX_SITES {
            page.add(site(&format!("https://{index}.test/"), "x"), &[])
                .unwrap();
        }
        assert!(page.add(site("https://more.test/", "x"), &[]).is_err());
        page.set_page(StartPage::Address("https://www.google.com/".into()))
            .unwrap();
        let page = open(&dir);
        assert_eq!(page.address(), Some("https://www.google.com/"));
        assert_eq!(page.sites(&[]).len(), MAX_SITES);
        // A file edited by hand cannot make a new tab open a local file.
        std::fs::write(
            dir.path().join("new-tab.json"),
            br#"{"version":1,"page":{"kind":"address","url":"file:///etc/passwd"},"sites":[{"url":"javascript:x","title":"x"},{"url":"https://ok.test/","title":"ok"}]}"#,
        )
        .unwrap();
        let page = open(&dir);
        assert_eq!(page.page(), &StartPage::Builtin);
        assert_eq!(urls(&page.sites(&[])), ["https://ok.test/"]);
    }
}
