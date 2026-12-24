//! Page features beyond loading: pop-up windows, permission requests, the
//! context menu, link previews, HTTPS-only mode, content blocking and the
//! engine settings that follow the preferences.

use super::*;

impl Browser {
    pub(super) fn connect_web_features(self: &Rc<Self>, tab: &Rc<Tab>, view: &TabView) {
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_create(move |web, action| {
            let (browser, tab) = upgrade(&weak, &weak_tab)?;
            browser.open_popup(&tab, web, action)
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_close(move |_| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab) {
                browser.close_from_page(&tab);
            }
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_permission_request(move |web, request| {
            match upgrade(&weak, &weak_tab) {
                Some((browser, tab)) => browser.permission_requested(&tab, web, request),
                None => request.deny(),
            }
            true
        });

        let weak = Rc::downgrade(self);
        view.web.connect_query_permission_state(move |_, query| {
            let Some(browser) = weak.upgrade() else {
                return false;
            };
            let permission = match query.name().as_deref() {
                Some("camera") => Permission::Camera,
                Some("microphone") => Permission::Microphone,
                Some("geolocation") => Permission::Location,
                Some("notifications") => Permission::Notifications,
                Some("clipboard-read") => Permission::Clipboard,
                _ => return false,
            };
            let Some(origin) = query
                .security_origin()
                .and_then(|origin| site_origin(&origin.to_str()))
            else {
                return false;
            };
            let state = match browser.sites.borrow().decision(&origin, permission) {
                Some(true) => webkit6::PermissionState::Granted,
                Some(false) => webkit6::PermissionState::Denied,
                None => webkit6::PermissionState::Prompt,
            };
            query.finish(state);
            true
        });

        let weak = Rc::downgrade(self);
        let private = tab.private;
        view.permissions.connect_answered(move |prompt, allowed| {
            // An answer given in a private tab holds for that request only:
            // remembering it would record the site.
            if !private
                && let Some(browser) = weak.upgrade()
                && let Request::Ask(remembered) = &prompt.kind
            {
                for permission in remembered {
                    browser.set_site_permission(&prompt.origin, *permission, Some(allowed));
                }
            }
        });

        let weak = Rc::downgrade(self);
        view.web.connect_context_menu(move |_, menu, hit| {
            if let Some(browser) = weak.upgrade()
                && let Some(actions) = browser.menu_actions.get()
            {
                let engine = preferences::current(&browser.preferences).search;
                context_menu::customize(menu, hit, actions, engine.label());
                if preferences::current(&browser.preferences).developer_tools {
                    menu.append(&webkit6::ContextMenuItem::from_gaction(
                        &actions.inspect,
                        crate::i18n::tr("Inspect Element"),
                        None,
                    ));
                }
            }
            false
        });

        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(tab);
        view.web.connect_mouse_target_changed(move |_, hit, _| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some(view) = tab.view()
            {
                // A dialog covers the page; its links are out of reach.
                let covered = browser
                    .window
                    .upgrade()
                    .is_some_and(|window| window.visible_dialog().is_some());
                let link = (hit.context_is_link() && !covered)
                    .then(|| hit.link_uri())
                    .flatten();
                view.show_link(link.as_deref());
            }
        });
    }

    /// Opens a page's `window.open` request as a tab next to it.
    fn open_popup(
        self: &Rc<Self>,
        opener: &Rc<Tab>,
        web: &webkit6::WebView,
        action: &webkit6::NavigationAction,
    ) -> Option<gtk4::Widget> {
        let (workspace, index) = self.tab_position(&opener.id)?;
        if self.workspaces.borrow()[workspace.index()].tabs.len() >= MAX_TABS {
            self.toast(crate::i18n::tr(
                "A page tried to open a tab, but this workspace has 100 tabs.",
            ));
            return None;
        }
        let uri = action
            .request()
            .and_then(|request| request.uri())
            .map(|uri| uri.to_string())
            .filter(|uri| !uri.is_empty())
            .unwrap_or_else(|| "about:blank".to_owned());
        // A window opened by a private page shares its session and stays
        // private.
        let tab = Rc::new(Tab::with_privacy(
            SavedTab {
                uri: uri.clone(),
                title: uri.clone(),
                folder: None,
            },
            opener.private,
        ));
        // The new tab opens next to its opener, in the same folder.
        tab.set_folder(opener.folder());
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(&tab);
        let view = Rc::new(TabView::new(
            Engine::Related(web),
            &self.web_settings,
            move || {
                if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                    && let Some(view) = tab.view()
                {
                    browser.retry(&tab, &view);
                }
            },
        ));
        tab.attach(view.clone());
        let view = &*view;
        view.opener.replace(Some(opener.id.clone()));
        *view.requested.borrow_mut() = uri.clone();
        self.connect_view(&tab, view);
        self.stack.add_child(&view.root);
        self.apply_filters(view, &uri);
        self.insert(workspace, tab.clone(), Some(index + 1));
        let weak = Rc::downgrade(self);
        let weak_tab = Rc::downgrade(&tab);
        view.web.connect_ready_to_show(move |_| {
            if let Some((browser, tab)) = upgrade(&weak, &weak_tab)
                && let Some((workspace, index)) = browser.tab_position(&tab.id)
            {
                browser.select(workspace, index);
            }
        });
        self.save_snapshot();
        Some(view.web.clone().upcast())
    }

    /// `window.close()`: closes the tab and returns to the page that opened it.
    fn close_from_page(self: &Rc<Self>, tab: &Rc<Tab>) {
        let opener = tab.view().and_then(|view| view.opener.borrow().clone());
        let was_active = self.is_active(tab);
        let id = tab.id.clone();
        let weak = Rc::downgrade(self);
        // The page is still running its own signal handler.
        glib::idle_add_local_once(move || {
            let Some(browser) = weak.upgrade() else {
                return;
            };
            browser.close(&id);
            if was_active
                && let Some(opener) = opener
                && let Some((workspace, index)) = browser.tab_position(&opener)
            {
                browser.select(workspace, index);
            }
        });
    }

    fn permission_requested(
        self: &Rc<Self>,
        tab: &Tab,
        web: &webkit6::WebView,
        request: &webkit6::PermissionRequest,
    ) {
        // Not the engine's address: during a load that is already the next
        // page's, and the one on the screen could ask in its name.
        let Some(origin) = tab
            .view_for(web)
            .and_then(|view| site_origin(&view.page_address()))
        else {
            request.deny();
            return;
        };
        // Under automation nobody may be there to answer: the client's
        // rule decides, and nothing is remembered for the site.
        if self.agent_answers_permission(&origin, request) {
            return;
        }
        if request.is::<webkit6::DeviceInfoPermissionRequest>() {
            // Device names are shared only with sites allowed to use them.
            let sites = self.sites.borrow();
            let allowed = [Permission::Camera, Permission::Microphone]
                .into_iter()
                .any(|permission| sites.decision(&origin, permission) == Some(true));
            if allowed {
                request.allow();
            } else {
                request.deny();
            }
            return;
        }
        let kind = permissions::classify(request);
        match &kind {
            Request::Automatic(true) => return request.allow(),
            Request::Automatic(false) => return request.deny(),
            Request::Ask(wanted) => {
                let sites = self.sites.borrow();
                let answers: Vec<_> = wanted
                    .iter()
                    .map(|permission| sites.decision(&origin, *permission))
                    .collect();
                if answers.contains(&Some(false)) {
                    return request.deny();
                }
                if answers.iter().all(|answer| *answer == Some(true)) {
                    drop(sites);
                    // A grant in regular use does not expire.
                    let mut sites = self.sites.borrow_mut();
                    for permission in wanted {
                        if let Err(error) = sites.touch(&origin, *permission) {
                            tracing::warn!("Could not refresh a site permission: {error}");
                        }
                    }
                    return request.allow();
                }
            }
            Request::AskOnce(_) => {}
        }
        let Some(view) = tab.view() else {
            return request.deny();
        };
        view.permissions.ask(Prompt {
            request: request.clone(),
            origin,
            kind,
        });
        if !self.is_active(tab) {
            self.toast(
                &crate::i18n::tr("{page} is asking for permission").replace("{page}", &tab.title()),
            );
        }
    }

    /// Remembers an answer, or forgets it with `None`.
    pub(super) fn set_site_permission(
        &self,
        origin: &str,
        permission: Permission,
        allowed: Option<bool>,
    ) {
        let result = {
            let mut sites = self.sites.borrow_mut();
            match allowed {
                Some(allowed) => sites.set(origin, permission, allowed),
                None => sites.forget(origin, permission),
            }
        };
        if let Err(error) = result {
            tracing::warn!("Could not save the site permission: {error}");
            self.toast(crate::i18n::tr(
                "Could not save the permission. Check disk space and profile permissions.",
            ));
        }
        if permission == Permission::Notifications
            && let Some(context) = webkit6::WebContext::default()
        {
            self.sync_notification_permissions(&context);
        }
    }

    pub(super) fn reset_site_permissions(&self) {
        if let Err(error) = self.sites.borrow_mut().clear_permissions() {
            tracing::warn!("Could not reset site permissions: {error}");
            self.toast(crate::i18n::tr(
                "Could not reset permissions. Check disk space and profile permissions.",
            ));
        }
        if let Some(context) = webkit6::WebContext::default() {
            self.sync_notification_permissions(&context);
        }
    }

    /// Gives WebKit the notification answers, so pages see them at once.
    pub(super) fn sync_notification_permissions(&self, context: &webkit6::WebContext) {
        let sites = self.sites.borrow();
        let origins = |allowed: bool| -> Vec<webkit6::SecurityOrigin> {
            sites
                .permissions()
                .iter()
                .filter(|entry| {
                    entry.permission == Permission::Notifications && entry.allowed == allowed
                })
                .map(|entry| webkit6::SecurityOrigin::for_uri(&entry.origin))
                .collect()
        };
        let allowed = origins(true);
        let denied = origins(false);
        context.initialize_notification_permissions(
            &allowed.iter().collect::<Vec<_>>(),
            &denied.iter().collect::<Vec<_>>(),
        );
    }

    /// The HTTPS address HTTPS-only mode loads instead of `uri`, if any.
    pub(super) fn https_upgrade(&self, uri: &str) -> Option<String> {
        if !preferences::current(&self.preferences).https_only {
            return None;
        }
        https_only::upgrade(uri, |host| self.insecure_allowed.borrow().contains(host))
    }

    /// Notes that `view` was sent to `target`, when HTTPS-only mode
    /// upgrades it, so that a failure of its HTTPS version can offer it.
    pub(super) fn note_upgrade(&self, view: &TabView, target: &str) {
        if self.https_upgrade(target).is_some() {
            let mut upgrades = view.upgrades.borrow_mut();
            if !upgrades.iter().any(|known| known == target) {
                upgrades.push(target.to_owned());
            }
        }
    }

    /// A page of this load redirected to plain HTTP on a host whose HTTPS
    /// version was already asked for: the site has no secure version, so
    /// the user is asked before its plain page opens. Returns true then.
    pub(super) fn downgraded_again(
        self: &Rc<Self>,
        tab: &Tab,
        view: &TabView,
        target: &str,
    ) -> bool {
        if self.https_upgrade(target).is_none() {
            return false;
        }
        let host = |uri: &str| {
            url::Url::parse(uri)
                .ok()
                .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        };
        let original = view
            .upgrades
            .borrow()
            .iter()
            .find(|known| host(known) == host(target))
            .cloned();
        let Some(original) = original else {
            return false;
        };
        view.web.stop_loading();
        self.show_https_unavailable(tab, view, &original);
        true
    }

    /// Handles a failed page load that HTTPS-only mode caused. Returns
    /// true if it was one.
    pub(super) fn secure_upgrade_failed(
        self: &Rc<Self>,
        tab: &Tab,
        view: &TabView,
        failed: &str,
    ) -> bool {
        // A plain page on a port other than 80, which the filter blocks
        // before it is asked for: the browser asks for its HTTPS version.
        if self.https.filter.borrow().is_some()
            && let Some(secure) = self.https_upgrade(failed)
        {
            self.note_upgrade(view, failed);
            let web = view.web.clone();
            glib::idle_add_local_once(move || web.load_uri(&secure));
            return true;
        }
        let original = view
            .upgrades
            .borrow()
            .iter()
            .find(|original| https_only::is_upgrade_of(original, failed))
            .cloned();
        match original {
            Some(original) => {
                self.show_https_unavailable(tab, view, &original);
                true
            }
            None => false,
        }
    }

    fn show_https_unavailable(self: &Rc<Self>, tab: &Tab, view: &TabView, original: &str) {
        view.upgrades.borrow_mut().clear();
        let host = url::Url::parse(original)
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
            .unwrap_or_default();
        *view.requested.borrow_mut() = original.to_owned();
        tab.update(original, original);
        view.show_problem(
            crate::i18n::tr("Secure connection unavailable"),
            &crate::i18n::tr(
                "{host} does not support a secure connection. Others on your network could see or change what you send and receive on this site."
            )
            .replace("{host}", &host),
            "channel-insecure-symbolic",
        );
        let weak = Rc::downgrade(self);
        let web = view.web.downgrade();
        let original = original.to_owned();
        view.set_alternative(crate::i18n::tr("Continue to HTTP Site"), move || {
            let Some(browser) = weak.upgrade() else {
                return;
            };
            browser.insecure_allowed.borrow_mut().insert(host.clone());
            // The plain page loads once the filter lets it through.
            let (web, original) = (web.clone(), original.clone());
            browser.compile_https_filter(Some(Box::new(move || {
                if let Some(web) = web.upgrade() {
                    web.load_uri(&original);
                }
            })));
        });
        self.display_active_address(tab);
        self.refresh_view(tab, view);
        self.save_snapshot();
    }

    /// Turns the HTTPS-only filter on or off in every page.
    pub(super) fn set_https_only(self: &Rc<Self>, on: bool) {
        if on {
            if self.https.filter.borrow().is_none() {
                self.compile_https_filter(None);
            }
            return;
        }
        self.https.generation.set(self.https.generation.get() + 1);
        self.https.failed.set(false);
        self.https.after.borrow_mut().clear();
        if self.https.filter.take().is_some() {
            self.https.revision.set(self.https.revision.get() + 1);
            self.apply_filters_everywhere();
        }
        for decision in self.https.held.take() {
            decision.use_();
        }
    }

    /// Compiles the HTTPS-only filter for the hosts the user allowed, gives
    /// it to every page, lets the navigations that waited for it go on and
    /// then runs `then`.
    pub(super) fn compile_https_filter(self: &Rc<Self>, then: Option<Box<dyn FnOnce()>>) {
        if !preferences::current(&self.preferences).https_only {
            if let Some(then) = then {
                then();
            }
            return;
        }
        self.https.after.borrow_mut().extend(then);
        let generation = self.https.generation.get() + 1;
        self.https.generation.set(generation);
        let store = match self.https.store() {
            Ok(store) => store,
            Err(error) => {
                self.https_filter_failed(&error);
                return;
            }
        };
        let mut allowed: Vec<String> = self.insecure_allowed.borrow().iter().cloned().collect();
        allowed.sort();
        let rules = glib::Bytes::from_owned(https_only::filter_rules(&allowed).into_bytes());
        let weak = Rc::downgrade(self);
        store.save(
            https_only::FILTER_ID,
            &rules,
            gio::Cancellable::NONE,
            move |result| {
                let Some(browser) = weak.upgrade() else {
                    return;
                };
                // A later change compiles again; its result counts.
                if browser.https.generation.get() != generation {
                    return;
                }
                match result {
                    Ok(filter) => {
                        browser.https.failed.set(false);
                        browser.https.filter.replace(Some(filter));
                        browser.https.revision.set(browser.https.revision.get() + 1);
                        browser.apply_filters_everywhere();
                        for decision in browser.https.held.take() {
                            decision.use_();
                        }
                        for then in browser.https.after.take() {
                            then();
                        }
                    }
                    Err(error) => browser.https_filter_failed(&error.to_string()),
                }
            },
        );
    }

    /// Without its filter, HTTPS-only mode cannot upgrade a page before it
    /// is asked for: plain pages are refused instead.
    fn https_filter_failed(&self, error: &str) {
        tracing::error!("The HTTPS-only filter could not be made: {error}");
        self.https.failed.set(true);
        self.https.after.borrow_mut().clear();
        for decision in self.https.held.take() {
            decision.ignore();
        }
        self.toast(crate::i18n::tr(
            "HTTPS-only mode could not start. Pages over plain HTTP are not opened.",
        ));
    }

    /// Keeps a navigation to a page HTTPS-only mode upgrades until the
    /// mode's filter is in every page, or refuses it if the filter could
    /// not be made. Returns true when it took the decision.
    pub(super) fn hold_for_https_filter(
        &self,
        decision: &webkit6::PolicyDecision,
        target: Option<&str>,
    ) -> bool {
        if target
            .and_then(|target| self.https_upgrade(target))
            .is_none()
            || self.https.filter.borrow().is_some()
        {
            return false;
        }
        if self.https.failed.get() {
            decision.ignore();
        } else {
            self.https.held.borrow_mut().push(decision.clone());
        }
        true
    }

    /// Gives a page the current HTTPS-only filter, or takes it away.
    fn https_refilter(&self, view: &TabView) {
        // A filter with the same name replaces the one before it at once.
        match self.https.filter.borrow().as_ref() {
            Some(filter) => view.content.add_filter(filter),
            None => view.content.remove_filter_by_id(https_only::FILTER_ID),
        }
    }

    /// Gives a page the filters for the site it is loading.
    pub(super) fn apply_filters(&self, view: &TabView, uri: &str) {
        let host = url::Url::parse(uri)
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase));
        let blocked = host
            .as_deref()
            .is_none_or(|host| !self.sites.borrow().is_unblocked(host));
        let state = (self.blocker.revision(), blocked);
        if view.filter_state.replace(Some(state)) != Some(state) {
            self.blocker.apply(&view.content, blocked);
            // The filter of an automation client's own rules stays.
            self.agent_refilter(view);
        }
        let https = self.https.revision.get();
        if view.https_filter.replace(https) != https {
            self.https_refilter(view);
        }
    }

    pub(super) fn apply_filters_everywhere(&self) {
        for tab in self.loaded_tabs() {
            if let Some(view) = tab.view() {
                // The tab's own address changes only when a page commits:
                // during a load it still names the page before.
                let uri = view
                    .web
                    .uri()
                    .filter(|uri| !uri.is_empty())
                    .map_or_else(|| tab.uri(), |uri| uri.to_string());
                self.apply_filters(&view, &uri);
            }
        }
    }

    /// Tabs whose page has been created, in every workspace.
    pub(super) fn loaded_tabs(&self) -> Vec<Rc<Tab>> {
        self.workspaces
            .borrow()
            .iter()
            .flat_map(|group| group.tabs.iter())
            .filter(|tab| tab.view().is_some())
            .cloned()
            .collect()
    }

    /// Turns content blocking off (`true`) or on for a site.
    pub(super) fn set_unblocked(&self, host: &str, unblocked: bool) {
        if let Err(error) = self.sites.borrow_mut().set_unblocked(host, unblocked) {
            tracing::warn!("Could not save the blocking exception: {error}");
            self.toast(crate::i18n::tr(
                "Could not save the change. Check disk space and profile permissions.",
            ));
            return;
        }
        // Element hiding holds the exceptions itself; it follows once
        // compiled again (`ContentBlocker::when_hiding_ready`).
        let exceptions = self.sites.borrow().unblocked().to_vec();
        self.blocker.set_exceptions(&exceptions);
        self.apply_filters_everywhere();
    }

    /// Applies preferences that change the engine while it runs.
    pub(super) fn apply_preferences(self: &Rc<Self>, preferences: Preferences) {
        self.chrome.apply(crate::chrome::Layout::from(&preferences));
        self.toolbar.set_buttons(preferences.toolbar);
        self.apply_network_preferences(&self.network, preferences);
        let private = self.private_network.borrow().clone();
        if let Some(private) = private {
            self.apply_network_preferences(&private, preferences);
        }
        if let Some(context) = webkit6::WebContext::default() {
            if preferences.spell_check {
                let names = glib::language_names();
                let languages = spell_languages(names.iter().map(|name| name.as_str()));
                context.set_spell_checking_languages(
                    &languages.iter().map(String::as_str).collect::<Vec<_>>(),
                );
            }
            context.set_spell_checking_enabled(preferences.spell_check);
        }
        self.blocker.set_enabled(preferences.block_ads);
        self.set_https_only(preferences.https_only);
        for tab in self.loaded_tabs() {
            if let Some(view) = tab.view() {
                view.stylesheets.set_enabled(preferences.developer_tools);
                if !preferences.developer_tools {
                    super::panels::close_panels(&view);
                }
                view.web.set_zoom_level(self.saved_zoom(&tab.uri()));
            }
        }
    }

    /// Gives an engine session the cookie, tracking and proxy preferences.
    pub(super) fn apply_network_preferences(
        &self,
        session: &webkit6::NetworkSession,
        preferences: Preferences,
    ) {
        if let Some(cookies) = session.cookie_manager() {
            cookies.set_accept_policy(if preferences.block_third_party_cookies {
                webkit6::CookieAcceptPolicy::NoThirdParty
            } else {
                webkit6::CookieAcceptPolicy::Always
            });
        }
        session.set_itp_enabled(preferences.prevent_tracking);
        let manual = self
            .preferences
            .borrow()
            .as_ref()
            .map(|store| store.manual_proxy().clone())
            .unwrap_or_default();
        apply_proxy(session, preferences.proxy, &manual);
        // While the network is slowed down, the traffic goes through the
        // throttling proxy instead, also after a change of preferences
        // and in a private session opened later.
        if let Some(address) = self.throttle_proxy() {
            let settings = webkit6::NetworkProxySettings::new(Some(&address), &[]);
            session.set_proxy_settings(webkit6::NetworkProxyMode::Custom, Some(&settings));
        }
    }

    /// Searches the active page's selected text in a new tab.
    pub(super) fn search_selection(self: &Rc<Self>) {
        let Some(tab) = self.active() else { return };
        let Some(view) = tab.view() else { return };
        let weak = Rc::downgrade(self);
        view.web.evaluate_javascript(
            "window.getSelection().toString()",
            None,
            None,
            gio::Cancellable::NONE,
            move |result| {
                let Some(browser) = weak.upgrade() else {
                    return;
                };
                let text = result.map(|value| value.to_str().to_string());
                let text = text.as_deref().map(str::trim).unwrap_or_default();
                if text.is_empty() {
                    return;
                }
                let query: String = text.chars().take(500).collect();
                let engine = preferences::current(&browser.preferences).search;
                let private = browser.active().is_some_and(|tab| tab.private);
                browser.new_tab_in(
                    browser.workspace.get(),
                    &engine.search_url(&query),
                    true,
                    private,
                );
            },
        );
    }
}

/// Routes a session through the system's proxy settings, no proxy, or the
/// manual one. A manual mode without an address falls back to the system.
fn apply_proxy(
    session: &webkit6::NetworkSession,
    mode: bitter_core::config::ProxyMode,
    manual: &bitter_core::config::ManualProxy,
) {
    use bitter_core::config::ProxyMode;
    match mode {
        ProxyMode::Manual if !manual.url.is_empty() => {
            let ignore: Vec<&str> = manual.ignore.iter().map(String::as_str).collect();
            let settings = webkit6::NetworkProxySettings::new(Some(&manual.url), &ignore);
            session.set_proxy_settings(webkit6::NetworkProxyMode::Custom, Some(&settings));
        }
        ProxyMode::Direct => {
            session.set_proxy_settings(webkit6::NetworkProxyMode::NoProxy, None);
        }
        ProxyMode::System | ProxyMode::Manual => {
            session.set_proxy_settings(webkit6::NetworkProxyMode::Default, None);
        }
    }
}

/// Spell checking dictionaries for the user's languages, such as `pt_BR`.
fn spell_languages<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut languages = Vec::new();
    for name in names {
        let base = name.split(['.', '@']).next().unwrap_or_default();
        let (language, region) = base.split_once('_').unwrap_or((base, ""));
        let valid = (2..=3).contains(&language.len())
            && language.bytes().all(|byte| byte.is_ascii_lowercase())
            && (region.is_empty()
                || (region.len() == 2 && region.bytes().all(|byte| byte.is_ascii_uppercase())));
        if valid && !languages.iter().any(|known: &String| known == base) {
            languages.push(base.to_owned());
        }
    }
    // A language with a region covers the same language without one.
    let regional: Vec<String> = languages
        .iter()
        .filter(|name| name.contains('_'))
        .map(|name| name.split('_').next().unwrap_or_default().to_owned())
        .collect();
    languages.retain(|name| name.contains('_') || !regional.contains(name));
    languages.truncate(3);
    if languages.is_empty() {
        languages.push("en_US".to_owned());
    }
    languages
}

#[cfg(test)]
mod tests {
    use super::spell_languages;

    #[test]
    fn spell_languages_follow_the_locale_without_duplicates() {
        assert_eq!(
            spell_languages(
                [
                    "pt_BR.UTF-8",
                    "pt_BR",
                    "pt.UTF-8",
                    "pt",
                    "en_US",
                    "C.UTF-8",
                    "C"
                ]
                .into_iter()
            ),
            ["pt_BR", "en_US"]
        );
        assert_eq!(spell_languages(["de"].into_iter()), ["de"]);
        assert_eq!(spell_languages(["C", "POSIX"].into_iter()), ["en_US"]);
        assert_eq!(
            spell_languages(["sr_RS@latin", "fr_FR", "es_ES", "it_IT"].into_iter()),
            ["sr_RS", "fr_FR", "es_ES"]
        );
    }
}

/// The content filter of HTTPS-only mode and the navigations waiting for it.
#[derive(Default)]
pub(super) struct HttpsFilter {
    /// Where the engine keeps the compiled filter: a private directory of
    /// this window, removed with it, as the filter names the hosts the user
    /// opened over HTTP.
    store: RefCell<Option<(webkit6::UserContentFilterStore, std::path::PathBuf)>>,
    filter: RefCell<Option<webkit6::UserContentFilter>>,
    /// Changes whenever `filter` does, so pages know to update theirs.
    revision: Cell<u64>,
    /// Counts compilations: only the result of the last one is used.
    generation: Cell<u64>,
    /// The filter could not be made: plain pages are refused.
    failed: Cell<bool>,
    /// Navigations to plain pages that wait for the first filter.
    held: RefCell<Vec<webkit6::PolicyDecision>>,
    /// What runs once the filter being compiled is in every page.
    after: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl HttpsFilter {
    fn store(&self) -> Result<webkit6::UserContentFilterStore, String> {
        if let Some((store, _)) = self.store.borrow().as_ref() {
            return Ok(store.clone());
        }
        let base = glib::user_runtime_dir();
        let name = format!("bitter-https-only-{}", uuid::Uuid::new_v4());
        let folder = if base.is_dir() {
            base.join(name)
        } else {
            std::env::temp_dir().join(name)
        };
        std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
            .create(&folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        let store = webkit6::UserContentFilterStore::new(&folder.to_string_lossy());
        self.store.replace(Some((store.clone(), folder)));
        Ok(store)
    }
}

impl Drop for HttpsFilter {
    fn drop(&mut self) {
        if let Some((_, folder)) = self.store.get_mut().take() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}
