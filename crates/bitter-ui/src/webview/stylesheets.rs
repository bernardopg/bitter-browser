//! CSS resources of the current document, for the native Elements panel.
//! Keep WebKit handles only. Opening Rules reads the original bytes on demand
//! without a second fetch, a network log or any change to the page's CORS rights.
use std::cell::RefCell;
use std::rc::Rc;
use webkit6::prelude::*;

type Resources = Rc<RefCell<Vec<(String, webkit6::WebResource)>>>;

#[derive(Default)]
pub struct Stylesheets(RefCell<Resources>, std::cell::Cell<bool>);

impl Stylesheets {
    pub fn watch(web: &webkit6::WebView) -> Rc<Self> {
        let sheets = Rc::new(Self::default());
        let current = Rc::downgrade(&sheets);
        web.connect_load_changed(move |_, event| {
            if event == webkit6::LoadEvent::Started
                && let Some(current) = current.upgrade()
            {
                current.clear();
            }
        });
        let current = Rc::downgrade(&sheets);
        web.connect_resource_load_started(move |_, resource, request| {
            let (Some(current), Some(url)) = (current.upgrade(), request.uri()) else {
                return;
            };
            if !current.1.get() || url.len() > 8192 {
                return;
            }
            // Late replies from a previous navigation cannot enter the new list.
            let document = Rc::downgrade(&current.0.borrow());
            resource.connect_finished(move |resource| {
                let (Some(resources), Some(response)) = (document.upgrade(), resource.response())
                else {
                    return;
                };
                if response.mime_type().as_deref() != Some("text/css")
                    || !matches!(response.status_code(), 200 | 304)
                    || response.content_length() > super::agent_log::KEPT_BODY_BYTES as u64
                {
                    return;
                }
                let mut entries = resources.borrow_mut();
                if entries.len() < 128 {
                    entries.push((url.to_string(), resource.clone()));
                }
            });
        });
        sheets
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.1.set(enabled);
        if !enabled {
            self.clear();
        }
    }

    pub fn clear(&self) {
        self.0.replace(Default::default());
    }

    pub fn find(&self, url: &str) -> Option<webkit6::WebResource> {
        self.0
            .borrow()
            .borrow()
            .iter()
            .rev()
            .find(|(initial, resource)| initial == url || resource.uri().as_deref() == Some(url))
            .map(|(_, resource)| resource.clone())
    }
}
