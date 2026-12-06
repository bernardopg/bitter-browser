use gtk4::prelude::*;

pub struct Actions {
    container: gtk4::Box,
    back: gtk4::Button,
    forward: gtk4::Button,
    reload: gtk4::Button,
}

impl Actions {
    pub fn new() -> Self {
        let container = gtk4::Box::builder().spacing(4).build();
        let back = button("go-previous-symbolic", "Back (Alt+Left)", "win.back");
        let forward = button("go-next-symbolic", "Forward (Alt+Right)", "win.forward");
        let reload = button("view-refresh-symbolic", "Reload (Ctrl+R)", "win.reload");
        for button in [&back, &forward, &reload] {
            container.append(button);
        }
        Self {
            container,
            back,
            forward,
            reload,
        }
    }

    pub fn widget(&self) -> &gtk4::Widget {
        self.container.upcast_ref()
    }

    /// Shows or hides Back and Forward together, and Reload.
    pub fn set_buttons(&self, navigation: bool, reload: bool) {
        self.back.set_visible(navigation);
        self.forward.set_visible(navigation);
        self.reload.set_visible(reload);
        // An empty group takes no room in the header bar.
        self.container.set_visible(navigation || reload);
    }

    #[cfg(test)]
    pub fn visible_buttons(&self) -> Vec<String> {
        [&self.back, &self.forward, &self.reload]
            .into_iter()
            .filter(|button| button.is_visible())
            .filter_map(|button| button.action_name().map(|name| name.to_string()))
            .collect()
    }

    pub fn refresh(&self, back: bool, forward: bool, loading: bool) {
        self.back.set_sensitive(back);
        self.forward.set_sensitive(forward);
        self.reload.set_icon_name(if loading {
            "process-stop-symbolic"
        } else {
            "view-refresh-symbolic"
        });
        let label = if loading {
            "Stop loading (Escape)"
        } else {
            "Reload (Ctrl+R)"
        };
        self.reload.set_tooltip_text(Some(label));
        self.reload
            .update_property(&[gtk4::accessible::Property::Label(label)]);
    }
}

fn button(icon: &str, title: &str, action: &str) -> gtk4::Button {
    let button = gtk4::Button::builder()
        .icon_name(icon)
        .tooltip_text(title)
        .action_name(action)
        .build();
    button.update_property(&[gtk4::accessible::Property::Label(title)]);
    button
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gtk_lock;

    #[gtk4::test]
    fn reload_becomes_stop_while_loading() {
        let _guard = gtk_lock();
        let actions = Actions::new();
        assert_eq!(actions.back.action_name().as_deref(), Some("win.back"));
        assert_eq!(
            actions.forward.action_name().as_deref(),
            Some("win.forward")
        );
        assert_eq!(actions.reload.action_name().as_deref(), Some("win.reload"));

        actions.refresh(false, true, true);
        assert!(!actions.back.is_sensitive());
        assert!(actions.forward.is_sensitive());
        assert_eq!(
            actions.reload.icon_name().as_deref(),
            Some("process-stop-symbolic")
        );
        assert_eq!(
            actions.reload.tooltip_text().as_deref(),
            Some("Stop loading (Escape)")
        );

        actions.refresh(true, false, false);
        assert!(actions.back.is_sensitive());
        assert!(!actions.forward.is_sensitive());
        assert_eq!(
            actions.reload.icon_name().as_deref(),
            Some("view-refresh-symbolic")
        );
        assert_eq!(
            actions.reload.tooltip_text().as_deref(),
            Some("Reload (Ctrl+R)")
        );
        assert_eq!(actions.widget().observe_children().n_items(), 3);
    }
}
