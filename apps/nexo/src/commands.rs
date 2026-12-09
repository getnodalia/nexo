// SPDX-License-Identifier: MIT OR Apache-2.0
//! Everything the person can ask for is a command: the menus, the shortcuts, the command search
//! and the buttons all run these.

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::i18n::tr;

/// Where a command is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    File,
    Edit,
    Lifecycle,
    View,
    Go,
    App,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::File,
        Category::Edit,
        Category::Lifecycle,
        Category::View,
        Category::Go,
        Category::App,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::File => "File",
            Category::Edit => "Edit",
            Category::Lifecycle => "Life cycle",
            Category::View => "View",
            Category::Go => "Go",
            Category::App => "Application",
        }
    }
}

const CMD: Modifiers = Modifiers::COMMAND;
const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CMD_SHIFT: Modifiers = Modifiers {
    alt: false,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};

type Key_ = Option<(Modifiers, Key)>;

macro_rules! commands {
    ($($name:ident, $id:literal, $label:literal, $cat:ident, $icon:literal, $key:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Cmd { $($name,)* }

        impl Cmd {
            pub const ALL: &'static [Cmd] = &[$(Cmd::$name,)*];

            /// The stable id the global menu and automation use.
            pub fn id(self) -> &'static str {
                match self { $(Cmd::$name => $id,)* }
            }

            /// The English label (translated where it is drawn).
            pub fn label(self) -> &'static str {
                match self { $(Cmd::$name => $label,)* }
            }

            pub fn category(self) -> Category {
                match self { $(Cmd::$name => Category::$cat,)* }
            }

            /// The icon in menus and the command search (an NDL icon name).
            pub fn icon(self) -> &'static str {
                match self { $(Cmd::$name => $icon,)* }
            }

            /// The shortcut, when it has one. Plain keys (no modifier) only act when no text
            /// field has the keyboard.
            pub fn shortcut(self) -> Option<KeyboardShortcut> {
                let key: Key_ = match self { $(Cmd::$name => $key,)* };
                key.map(|(m, k)| KeyboardShortcut::new(m, k))
            }
        }
    };
}

commands! {
    New, "file.new", "New project", File, "new", Some((CMD, Key::N));
    Open, "file.open", "Open…", File, "open", Some((CMD, Key::O));
    Save, "file.save", "Save", File, "save", Some((CMD, Key::S));
    SaveAs, "file.save_as", "Save as…", File, "save-as", Some((CMD_SHIFT, Key::S));
    Reload, "file.reload", "Reload from disk", File, "refresh", Some((CMD, Key::R));
    ExportCsv, "file.export_csv", "Export this view as CSV…", File, "export", Some((CMD_SHIFT, Key::E));
    CloseDocument, "file.close", "Close project", File, "close", Some((CMD, Key::W));
    Undo, "edit.undo", "Undo", Edit, "undo", Some((CMD, Key::Z));
    Redo, "edit.redo", "Redo", Edit, "redo", Some((CMD_SHIFT, Key::Z));
    AddRequirement, "edit.add_requirement", "Add a requirement", Edit, "flag", Some((SHIFT, Key::R));
    AddPart, "edit.add_part", "Add a part", Edit, "package", Some((SHIFT, Key::P));
    AddVerification, "edit.add_verification", "Add a verification", Edit, "check-square", Some((SHIFT, Key::V));
    AddRisk, "edit.add_risk", "Add a risk", Edit, "warning", Some((SHIFT, Key::K));
    AddArtifact, "edit.add_artifact", "Add a file from another app", Edit, "link", Some((SHIFT, Key::A));
    Delete, "edit.delete", "Delete", Edit, "delete", Some((NONE, Key::Delete));
    ToReview, "life.review", "Send to review", Lifecycle, "forward", None;
    Release, "life.release", "Release", Lifecycle, "lock", None;
    Reopen, "life.reopen", "Reopen", Lifecycle, "unlock", None;
    MakeObsolete, "life.obsolete", "Retire", Lifecycle, "archive", None;
    NewChange, "life.new_change", "Open an engineering change", Lifecycle, "change-next", Some((CMD_SHIFT, Key::C));
    CaptureBaseline, "life.baseline", "Capture a baseline", Lifecycle, "bookmark", Some((CMD_SHIFT, Key::B));
    RecordArtifacts, "life.record_artifacts", "Record the files' checksums", Lifecycle, "shield", None;
    ShowItems, "view.items", "Show the items", View, "list", Some((CMD, Key::Num1));
    ShowMatrix, "view.matrix", "Show the verification matrix", View, "table", Some((CMD, Key::Num2));
    ShowTrace, "view.trace", "Show traceability and impact", View, "trace-precedents", Some((CMD, Key::Num3));
    ShowBom, "view.bom", "Show the bill of materials", View, "library", Some((CMD, Key::Num4));
    ShowFmea, "view.fmea", "Show the risk table", View, "chart-bar", Some((CMD, Key::Num5));
    ShowChanges, "view.changes", "Show the engineering changes", View, "change-accept", Some((CMD, Key::Num6));
    ShowBaselines, "view.baselines", "Show the baselines", View, "compare", Some((CMD, Key::Num7));
    ShowArtifacts, "view.artifacts", "Show the linked files", View, "folder", Some((CMD, Key::Num8));
    ToggleNavigator, "view.navigator", "Show the navigator", View, "navigator", Some((CMD, Key::B));
    ToggleProperties, "view.properties", "Show the properties", View, "properties", Some((CMD_SHIFT, Key::P));
    ToggleBottomPanel, "view.bottom_panel", "Show the checks panel", View, "panel-bottom", Some((CMD, Key::J));
    Home, "go.home", "Home", Go, "home", Some((CMD_SHIFT, Key::H));
    NextFinding, "go.next_finding", "Next finding", Go, "arrow-down", Some((NONE, Key::F8));
    PreviousFinding, "go.previous_finding", "Previous finding", Go, "arrow-up", Some((SHIFT, Key::F8));
    NextDocument, "go.next_document", "Next project", Go, "chevron-right", Some((CMD, Key::Tab));
    PreviousDocument, "go.previous_document", "Previous project", Go, "chevron-left", Some((CMD_SHIFT, Key::Tab));
    CommandSearch, "app.search", "Search commands…", Go, "search", Some((CMD, Key::K));
    Preferences, "app.preferences", "Preferences", App, "settings", Some((CMD, Key::Comma));
    KeyboardShortcuts, "app.shortcuts", "Keyboard shortcuts", App, "keyboard", Some((CMD, Key::Slash));
    CheckForUpdates, "app.updates", "Check for updates…", App, "refresh", None;
    About, "app.about", "About Nexo", App, "info", None;
    Quit, "app.quit", "Quit", App, "log-out", Some((CMD, Key::Q));
}

impl Cmd {
    pub fn from_id(id: &str) -> Option<Cmd> {
        Cmd::ALL.iter().copied().find(|c| c.id() == id)
    }

    /// The label in the current language.
    pub fn translated(self) -> &'static str {
        tr(self.label())
    }

    /// The shortcut as the platform writes it (`Ctrl+S`, `⌘S`).
    pub fn shortcut_label(self, mac: bool) -> Option<String> {
        self.shortcut().map(|s| label_of(&s, mac))
    }

    /// Whether a text field answers this command itself while the person types in it.
    pub fn is_text_edit_key(self) -> bool {
        matches!(self, Cmd::Undo | Cmd::Redo)
    }

    /// Whether the shortcut has no modifier, so a text field must keep it for typing.
    pub fn is_plain_key(self) -> bool {
        self.shortcut().is_some_and(|k| {
            let m = k.modifiers;
            !(m.command || m.ctrl || m.alt || m.mac_cmd)
        })
    }
}

fn key_name(key: Key) -> String {
    match key {
        Key::Enter => "Enter".to_owned(),
        Key::Delete => "Delete".to_owned(),
        Key::Comma => ",".to_owned(),
        Key::Slash => "/".to_owned(),
        Key::Num1 => "1".to_owned(),
        Key::Num2 => "2".to_owned(),
        Key::Num3 => "3".to_owned(),
        Key::Num4 => "4".to_owned(),
        Key::Num5 => "5".to_owned(),
        Key::Num6 => "6".to_owned(),
        Key::Num7 => "7".to_owned(),
        Key::Num8 => "8".to_owned(),
        other => other.name().to_owned(),
    }
}

/// How a shortcut is written on this platform.
pub fn label_of(s: &KeyboardShortcut, mac: bool) -> String {
    let m = s.modifiers;
    let key = key_name(s.logical_key);
    if mac {
        let mut out = String::new();
        if m.alt {
            out.push('⌥');
        }
        if m.shift {
            out.push('⇧');
        }
        if m.command {
            out.push('⌘');
        }
        out.push_str(&key);
        out
    } else {
        let mut parts: Vec<&str> = Vec::new();
        if m.command {
            parts.push("Ctrl");
        }
        if m.alt {
            parts.push("Alt");
        }
        if m.shift {
            parts.push("Shift");
        }
        let mut out = parts.join("+");
        if !out.is_empty() {
            out.push('+');
        }
        out.push_str(&key);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_found_again() {
        let mut seen = HashSet::new();
        for c in Cmd::ALL {
            assert!(seen.insert(c.id()), "{} twice", c.id());
            assert_eq!(Cmd::from_id(c.id()), Some(*c));
        }
        assert_eq!(Cmd::from_id("nope"), None);
    }

    #[test]
    fn no_two_commands_share_a_shortcut() {
        let mut seen = HashSet::new();
        for c in Cmd::ALL {
            if let Some(k) = c.shortcut() {
                assert!(
                    seen.insert((k.modifiers.command, k.modifiers.shift, k.logical_key)),
                    "{}: {k:?} is taken",
                    c.id()
                );
            }
        }
    }

    #[test]
    fn every_category_is_used() {
        for cat in Category::ALL {
            assert!(Cmd::ALL.iter().any(|c| c.category() == cat), "{cat:?}");
        }
    }

    #[test]
    fn shortcuts_are_written_for_the_platform() {
        assert_eq!(Cmd::Open.shortcut_label(false).as_deref(), Some("Ctrl+O"));
        assert_eq!(
            Cmd::Home.shortcut_label(false).as_deref(),
            Some("Ctrl+Shift+H")
        );
        assert_eq!(Cmd::Home.shortcut_label(true).as_deref(), Some("⇧⌘H"));
        assert_eq!(
            Cmd::NextFinding.shortcut_label(false).as_deref(),
            Some("F8")
        );
        assert_eq!(Cmd::About.shortcut_label(false), None);
    }

    #[test]
    fn every_icon_exists_in_ndl() {
        for c in Cmd::ALL {
            assert!(
                nodalia_theme::icons::get(c.icon()).is_some(),
                "{c:?}: no NDL icon called {}",
                c.icon()
            );
        }
    }
}
