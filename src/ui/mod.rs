//! egui UI: theme helpers, shared state and the individual pages.

pub mod about;
pub mod control;
pub mod live;
pub mod osd;
pub mod profiles;
pub mod settings;
pub mod theme;

use std::collections::HashSet;
use std::time::Instant;

use crate::config::Profile;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Profiles,
    Control,
    Live,
    Settings,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProfileTab {
    Assignments,
    Groups,
}

pub struct EditProfile {
    pub id: String,
    pub profile: Profile,
}

pub struct Toast {
    pub error: bool,
    pub text: String,
    pub until: Instant,
}

pub struct UiState {
    pub page: Page,
    pub selected_profile: Option<String>,
    pub profile_tab: ProfileTab,
    pub selected_group: Option<String>,
    pub selected_control: Option<String>,
    pub edit_profile: Option<EditProfile>,
    pub last_snapshot_profile: Option<(String, Profile)>,
    pub toasts: Vec<Toast>,
    pub toast_seq: u64,
    /// Control id (in the edited profile) currently capturing a key combo.
    pub capturing_key: Option<String>,
    pub confirm_delete_profile: Option<String>,
    /// Groups whose assignment list is expanded on the Profiles page.
    pub expanded_groups: HashSet<String>,
    pub show_midi_log: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            page: Page::Profiles,
            selected_profile: None,
            profile_tab: ProfileTab::Assignments,
            selected_group: None,
            selected_control: None,
            edit_profile: None,
            last_snapshot_profile: None,
            toasts: Vec::new(),
            toast_seq: 0,
            capturing_key: None,
            confirm_delete_profile: None,
            expanded_groups: HashSet::new(),
            show_midi_log: true,
        }
    }
}

impl UiState {
    pub fn toast(&mut self, error: bool, text: impl Into<String>) {
        self.toast_seq += 1;
        self.toasts.push(Toast {
            error,
            text: text.into(),
            until: Instant::now() + std::time::Duration::from_secs(5),
        });
    }

    pub fn prune_toasts(&mut self) {
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
    }
}
