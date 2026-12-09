//! Client contexts: the tabs of one client in a browser that several
//! clients share.
//!
//! A client that names a context in `session.hello` sees and uses only
//! the tabs opened in that context: the tabs it opened, the pop-ups of
//! those tabs, and the tabs other connections of the same context opened.
//! A call without a tab goes to the context's own current tab, never to
//! the tab on screen, so two MCP servers on one browser do not navigate
//! each other's pages. The browser keeps one [`Context`] per name and
//! closes its tabs when the last connection of that name ends.
//!
//! This module holds the rules only, without the browser: what a call
//! becomes before the browser runs it ([`Context::before`]) and what its
//! answer changes ([`Context::after`]).

use serde_json::{Value, json};

use crate::protocol::{ErrorKind, RpcError};
use crate::tools::TOOLS;

/// Whether a context may have this name: the rules of a session name.
pub fn valid_name(name: &str) -> bool {
    crate::paths::valid_session_name(name)
}

/// The tabs of one context, by the ids the browser gives them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Context {
    /// In the order they joined the context.
    tabs: Vec<String>,
    /// The tab calls without a tab go to.
    current: Option<String>,
}

/// What the answer of a call changes in the context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// Nothing but the pop-ups the call opened, if any.
    Nothing,
    /// The call opened a tab; with `select`, it becomes the current one.
    Opened { select: bool },
    /// The tab became the current one.
    Selected(String),
    /// The tab was closed.
    Closed(String),
    /// The list of tabs: the answer keeps this context's tabs only.
    List,
}

impl Context {
    /// The context's tabs, in the order they joined it.
    pub fn tabs(&self) -> &[String] {
        &self.tabs
    }

    /// The tab calls without a tab go to.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Prepares a call made in this context: a call without a tab gets
    /// the current tab, a tab id is looked for among the context's tabs
    /// only, and the first `page.navigate` of a context without a tab
    /// opens one instead. `method` and `params` are changed in place.
    pub fn before(&self, method: &mut String, params: &mut Value) -> Result<After, RpcError> {
        if params.is_null() {
            *params = json!({});
        }
        let given = params.get("tab").and_then(Value::as_str).map(str::to_owned);
        match method.as_str() {
            "tabs.list" => return Ok(After::List),
            "tabs.open" => {
                let background = params.get("background") == Some(&Value::Bool(true));
                return Ok(After::Opened {
                    select: !background || self.current.is_none(),
                });
            }
            "page.navigate" if given.is_none() && self.current.is_none() => {
                *method = "tabs.open".to_owned();
                return Ok(After::Opened { select: true });
            }
            _ => {}
        }
        if !takes_a_tab(method) || !params.is_object() {
            return Ok(After::Nothing);
        }
        let tab = match given {
            Some(given) => self.resolve(&given)?,
            None => self.current.clone().ok_or_else(|| {
                RpcError::new(
                    ErrorKind::NoSuchTab,
                    "This client has no tab open yet: open one with `open` (browser_open) or \
                     go to an address with `goto` (browser_goto). Other clients' tabs are not \
                     used.",
                )
            })?,
        };
        params["tab"] = json!(tab);
        Ok(match method.as_str() {
            "tabs.select" => After::Selected(tab),
            "tabs.close" => After::Closed(tab),
            _ => After::Nothing,
        })
    }

    /// Takes in what the answer of a call changed: tabs opened, selected
    /// or closed, and pop-ups. The answer of `tabs.list` is cut down to
    /// the context's tabs, with `active` marking its current tab.
    pub fn after(&mut self, after: &After, result: &mut Value) {
        match after {
            After::Nothing => {}
            After::Opened { select } => {
                if let Some(tab) = result.get("tab").and_then(Value::as_str) {
                    let tab = tab.to_owned();
                    self.join(&tab);
                    if *select || self.current.is_none() {
                        self.current = Some(tab);
                    }
                }
            }
            After::Selected(tab) => self.current = Some(tab.clone()),
            After::Closed(tab) => self.leave(tab),
            After::List => self.list(result),
        }
        // A click or a key that opened pop-ups: they are this context's.
        if let Some(opened) = result.get("opened").and_then(Value::as_array) {
            for tab in opened.iter().filter_map(Value::as_str) {
                self.join(tab);
            }
        }
    }

    /// The id among the context's tabs that `given` names: the whole id
    /// or the start of it, as the browser takes them.
    fn resolve(&self, given: &str) -> Result<String, RpcError> {
        let matching: Vec<&String> = self
            .tabs
            .iter()
            .filter(|tab| given.len() >= 4 && (tab.starts_with(given) || given.starts_with(*tab)))
            .collect();
        match matching.as_slice() {
            [tab] => Ok((*tab).clone()),
            [] => Err(RpcError::new(
                ErrorKind::NoSuchTab,
                format!(
                    "This client has no tab with the id “{given}”. List the tabs to see its own; \
                     other clients' tabs are not shown."
                ),
            )),
            _ => Err(RpcError::new(
                ErrorKind::NoSuchTab,
                format!("More than one tab's id starts with “{given}”."),
            )),
        }
    }

    fn join(&mut self, tab: &str) {
        if !self.tabs.iter().any(|known| known == tab) {
            self.tabs.push(tab.to_owned());
        }
    }

    fn leave(&mut self, tab: &str) {
        self.tabs.retain(|known| known != tab);
        if self.current.as_deref() == Some(tab) {
            self.current = self.tabs.last().cloned();
        }
    }

    /// Keeps the context's tabs in the answer of `tabs.list`, takes in
    /// the pop-ups its tabs opened, and forgets tabs that are gone.
    fn list(&mut self, result: &mut Value) {
        let Some(all) = result.get("tabs").and_then(Value::as_array).cloned() else {
            return;
        };
        let id = |tab: &Value| tab.get("id").and_then(Value::as_str).map(str::to_owned);
        // Tabs closed by their page or by the person are gone.
        let open: Vec<String> = all.iter().filter_map(id).collect();
        for gone in self
            .tabs
            .clone()
            .into_iter()
            .filter(|tab| !open.contains(tab))
        {
            self.leave(&gone);
        }
        // Pop-ups of pop-ups: until no tab joins.
        loop {
            let before = self.tabs.len();
            for tab in &all {
                let opener = tab.get("opener").and_then(Value::as_str);
                if let (Some(tab), Some(opener)) = (id(tab), opener)
                    && self.tabs.iter().any(|known| known == opener)
                {
                    self.join(&tab);
                }
            }
            if self.tabs.len() == before {
                break;
            }
        }
        let mine: Vec<Value> = all
            .into_iter()
            .filter(|tab| id(tab).is_some_and(|tab| self.tabs.contains(&tab)))
            .map(|mut tab| {
                tab["active"] = json!(id(&tab).as_deref() == self.current.as_deref());
                tab
            })
            .collect();
        result["tabs"] = json!(mine);
    }
}

/// Whether a method takes a `tab`: every tool that names one.
fn takes_a_tab(method: &str) -> bool {
    TOOLS
        .iter()
        .filter(|tool| tool.method == method)
        .any(|tool| tool.params.iter().any(|param| param.name == "tab"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn before(context: &Context, method: &str, params: Value) -> (String, Value, After) {
        let (mut method, mut params) = (method.to_owned(), params);
        let after = context.before(&mut method, &mut params).unwrap();
        (method, params, after)
    }

    fn opened(context: &mut Context, tab: &str, background: bool) {
        let (_, _, after) = before(
            context,
            "tabs.open",
            json!({ "url": "https://example.org/", "background": background }),
        );
        context.after(&after, &mut json!({ "tab": tab }));
    }

    #[test]
    fn a_new_context_has_no_tab_and_its_first_address_opens_one() {
        let mut context = Context::default();
        let refused = context
            .before(&mut "page.snapshot".to_owned(), &mut json!({}))
            .unwrap_err();
        assert_eq!(refused.kind, ErrorKind::NoSuchTab);
        assert!(refused.message.contains("open one"), "{}", refused.message);
        // `goto` without a tab opens the context's first tab, instead of
        // taking the tab on screen.
        let (method, params, after) = before(
            &context,
            "page.navigate",
            json!({ "url": "https://example.org/" }),
        );
        assert_eq!(method, "tabs.open");
        assert_eq!(params, json!({ "url": "https://example.org/" }));
        context.after(&after, &mut json!({ "tab": "aaaa1111" }));
        assert_eq!(context.current(), Some("aaaa1111"));
        // Then calls without a tab go to it.
        let (method, params, after) = before(&context, "page.navigate", json!({ "url": "x" }));
        assert_eq!(method, "page.navigate");
        assert_eq!(params["tab"], "aaaa1111");
        assert_eq!(after, After::Nothing);
        let (_, params, _) = before(&context, "page.snapshot", Value::Null);
        assert_eq!(params, json!({ "tab": "aaaa1111" }));
        // Calls without a tab parameter are left as they are.
        let (method, params, after) = before(&context, "browser.info", json!({}));
        assert_eq!(
            (method.as_str(), params, after),
            ("browser.info", json!({}), After::Nothing)
        );
    }

    #[test]
    fn tabs_of_other_contexts_are_neither_listed_nor_used() {
        let mut context = Context::default();
        opened(&mut context, "aaaa1111", false);
        opened(&mut context, "bbbb2222", true);
        // A tab opened in the background joins, but does not become the
        // current one.
        assert_eq!(context.current(), Some("aaaa1111"));
        assert_eq!(context.tabs(), ["aaaa1111", "bbbb2222"]);
        // Ids are taken whole or by their start, among this context's.
        let (_, params, _) = before(
            &context,
            "page.click",
            json!({ "tab": "bbbb", "target": "e1" }),
        );
        assert_eq!(params["tab"], "bbbb2222");
        let (_, params, _) = before(&context, "page.read", json!({ "tab": "aaaa1111ffff" }));
        assert_eq!(params["tab"], "aaaa1111");
        for given in ["cccc3333", "aaa"] {
            let refused = context
                .before(&mut "page.read".to_owned(), &mut json!({ "tab": given }))
                .unwrap_err();
            assert_eq!(refused.kind, ErrorKind::NoSuchTab, "{given}");
        }
        // The list keeps this context's tabs and their pop-ups, marks
        // the current tab as active, and forgets tabs that are gone.
        opened(&mut context, "dddd4444", false);
        let mut list = json!({ "tabs": [
            { "id": "aaaa1111", "active": true, "opener": null },
            { "id": "cccc3333", "active": false, "opener": null },
            { "id": "dddd4444", "active": false, "opener": null },
            { "id": "eeee5555", "active": false, "opener": "dddd4444" },
            { "id": "ffff6666", "active": false, "opener": "eeee5555" },
            { "id": "9999aaaa", "active": false, "opener": "cccc3333" },
        ] });
        let (_, _, after) = before(&context, "tabs.list", json!({}));
        context.after(&after, &mut list);
        let ids: Vec<&str> = list["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tab| tab["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["aaaa1111", "dddd4444", "eeee5555", "ffff6666"]);
        let active: Vec<bool> = list["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tab| tab["active"] == true)
            .collect();
        assert_eq!(active, [false, true, false, false]);
        assert!(!context.tabs().contains(&"bbbb2222".to_owned()));
    }

    #[test]
    fn selecting_closing_and_pop_ups_change_the_current_tab() {
        let mut context = Context::default();
        opened(&mut context, "aaaa1111", false);
        opened(&mut context, "bbbb2222", false);
        assert_eq!(context.current(), Some("bbbb2222"));
        let (_, params, after) = before(&context, "tabs.select", json!({ "tab": "aaaa" }));
        assert_eq!(params["tab"], "aaaa1111");
        context.after(&after, &mut json!({ "message": "ok" }));
        assert_eq!(context.current(), Some("aaaa1111"));
        // A click that opens a pop-up: the pop-up joins the context.
        let (_, _, after) = before(&context, "page.click", json!({ "target": "e1" }));
        context.after(&after, &mut json!({ "opened": ["cccc3333"] }));
        assert_eq!(context.tabs(), ["aaaa1111", "bbbb2222", "cccc3333"]);
        assert_eq!(context.current(), Some("aaaa1111"));
        // Closing the current tab makes the last one current.
        let (_, _, after) = before(&context, "tabs.close", json!({ "tab": "aaaa1111" }));
        assert_eq!(after, After::Closed("aaaa1111".to_owned()));
        context.after(&after, &mut json!({ "message": "Closed" }));
        assert_eq!(context.current(), Some("cccc3333"));
        // A broken parameter list is left for the browser to refuse.
        let (_, params, after) = before(&context, "page.read", json!(["x"]));
        assert_eq!((params, after), (json!(["x"]), After::Nothing));
    }

    #[test]
    fn names_follow_the_rules_of_session_names() {
        assert!(valid_name("mcp-1234"));
        assert!(!valid_name(""));
        assert!(!valid_name("a b"));
        assert!(!valid_name(&"x".repeat(33)));
    }
}
