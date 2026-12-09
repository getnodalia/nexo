// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lookups over a project, built once per analysis so none of them rescans the lists.

use std::collections::HashMap;

use nexo_core::{Item, Link, LinkKind, Project, State};

pub struct Index<'a> {
    pub project: &'a Project,
    by_id: HashMap<&'a str, &'a Item>,
    from: HashMap<&'a str, Vec<&'a Link>>,
    to: HashMap<&'a str, Vec<&'a Link>>,
}

impl<'a> Index<'a> {
    pub fn new(project: &'a Project) -> Index<'a> {
        let mut by_id = HashMap::with_capacity(project.items.len());
        for item in &project.items {
            // With a repeated identifier the first item wins, as `Project::item` does.
            by_id.entry(item.id.as_str()).or_insert(item);
        }
        let mut from: HashMap<&str, Vec<&Link>> = HashMap::new();
        let mut to: HashMap<&str, Vec<&Link>> = HashMap::new();
        for link in &project.links {
            from.entry(link.from.as_str()).or_default().push(link);
            to.entry(link.to.as_str()).or_default().push(link);
        }
        Index {
            project,
            by_id,
            from,
            to,
        }
    }

    pub fn item(&self, id: &str) -> Option<&'a Item> {
        self.by_id.get(id).copied()
    }

    /// Whether `id` names an item that is still in use.
    pub fn is_live(&self, id: &str) -> bool {
        self.item(id).is_some_and(|i| i.state != State::Obsolete)
    }

    /// Links of `kind` that start at `id`.
    pub fn outbound(&self, id: &str, kind: LinkKind) -> impl Iterator<Item = &'a Link> + '_ {
        self.from
            .get(id)
            .into_iter()
            .flatten()
            .copied()
            .filter(move |l| l.kind == kind)
    }

    /// Links of `kind` that end at `id`.
    pub fn inbound(&self, id: &str, kind: LinkKind) -> impl Iterator<Item = &'a Link> + '_ {
        self.to
            .get(id)
            .into_iter()
            .flatten()
            .copied()
            .filter(move |l| l.kind == kind)
    }

    /// Every link that touches `id`, either way.
    pub fn touching(&self, id: &str) -> impl Iterator<Item = &'a Link> + '_ {
        self.from
            .get(id)
            .into_iter()
            .flatten()
            .chain(self.to.get(id).into_iter().flatten())
            .copied()
    }
}
