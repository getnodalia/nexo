// SPDX-License-Identifier: MIT OR Apache-2.0
//! The project and what hangs off it.

use serde::{Deserialize, Serialize};

use crate::id::Id;
use crate::item::Item;
use crate::link::Link;

/// The `format` field of every `.nexo` file.
pub const FORMAT: &str = "nexo";
/// The file format's version. A file with a higher one is refused, not guessed at.
pub const VERSION: u32 = 1;

/// Where an engineering change stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeState {
    #[default]
    Proposed,
    Approved,
    Implemented,
    Rejected,
}

impl ChangeState {
    pub const ALL: [ChangeState; 4] = [
        ChangeState::Proposed,
        ChangeState::Approved,
        ChangeState::Implemented,
        ChangeState::Rejected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ChangeState::Proposed => "Proposed",
            ChangeState::Approved => "Approved",
            ChangeState::Implemented => "Implemented",
            ChangeState::Rejected => "Rejected",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ChangeState::Proposed => "proposed",
            ChangeState::Approved => "approved",
            ChangeState::Implemented => "implemented",
            ChangeState::Rejected => "rejected",
        }
    }

    pub fn from_key(key: &str) -> Option<ChangeState> {
        ChangeState::ALL.iter().copied().find(|s| s.key() == key)
    }

    /// Whether a change in this state permits editing the items it names.
    pub fn authorises(self) -> bool {
        matches!(self, ChangeState::Approved | ChangeState::Implemented)
    }
}

/// An engineering change request or order: why released items are about to be edited, and which
/// ones. Approving it is what makes those edits legitimate when compared with a baseline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub state: ChangeState,
    #[serde(default)]
    pub affected: Vec<Id>,
}

/// A frozen copy of the items and links, to compare the project against later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    pub name: String,
    /// When it was captured, as the caller wrote it (`2026-12-09`). The model has no clock.
    pub at: String,
    pub items: Vec<Item>,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The currency part costs are in, as a code (`EUR`). Nexo does not convert.
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub changes: Vec<Change>,
    #[serde(default)]
    pub baselines: Vec<Baseline>,
}

impl Project {
    pub fn new(name: impl Into<String>) -> Project {
        Project {
            format: FORMAT.to_owned(),
            version: VERSION,
            name: name.into(),
            description: String::new(),
            currency: "EUR".to_owned(),
            items: Vec::new(),
            links: Vec::new(),
            changes: Vec::new(),
            baselines: Vec::new(),
        }
    }

    /// The first item with this identifier.
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id.as_str() == id)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id.as_str() == id)
    }

    pub fn change(&self, id: &str) -> Option<&Change> {
        self.changes.iter().find(|c| c.id.as_str() == id)
    }

    pub fn baseline(&self, name: &str) -> Option<&Baseline> {
        self.baselines.iter().find(|b| b.name == name)
    }

    /// Links that start at `id`.
    pub fn links_from<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Link> + 'a {
        self.links.iter().filter(move |l| l.from.as_str() == id)
    }

    /// Links that end at `id`.
    pub fn links_to<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Link> + 'a {
        self.links.iter().filter(move |l| l.to.as_str() == id)
    }
}
