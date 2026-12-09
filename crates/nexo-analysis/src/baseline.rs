// SPDX-License-Identifier: MIT OR Apache-2.0
//! Configuration control: what changed since a baseline, and whether released items were
//! changed with an approved engineering change behind them.

use std::collections::{HashMap, HashSet};

use nexo_core::{Baseline, Error, Item, Link, LinkKind, Project, State};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Delta {
    Added,
    Removed,
    Modified,
}

impl Delta {
    pub fn label(self) -> &'static str {
        match self {
            Delta::Added => "Added",
            Delta::Removed => "Removed",
            Delta::Modified => "Modified",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemDelta {
    pub id: String,
    pub delta: Delta,
    /// For a modification, which fields differ: `title`, `text`, `owner`, `tags`, `details`.
    pub fields: Vec<&'static str>,
    /// The item was in the `Released` state in the baseline, so it is under control.
    pub was_released: bool,
    /// An approved or implemented change names it.
    pub authorised: bool,
    /// Whether the life-cycle state differs (informative; moving through review is not a change).
    pub state_changed: bool,
}

impl ItemDelta {
    /// A released item whose content changed or that was removed, with no change behind it.
    pub fn is_uncontrolled(&self) -> bool {
        self.was_released && !self.authorised && self.delta != Delta::Added && self.is_content()
    }

    fn is_content(&self) -> bool {
        self.delta == Delta::Removed || !self.fields.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LinkDelta {
    pub from: String,
    pub to: String,
    pub kind: LinkKind,
    pub added: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub baseline: String,
    pub items: Vec<ItemDelta>,
    pub links: Vec<LinkDelta>,
}

impl Comparison {
    pub fn is_unchanged(&self) -> bool {
        self.items.is_empty() && self.links.is_empty()
    }

    pub fn uncontrolled(&self) -> impl Iterator<Item = &ItemDelta> {
        self.items.iter().filter(|d| d.is_uncontrolled())
    }
}

/// The project compared with the baseline called `name`.
pub fn compare(project: &Project, name: &str) -> Result<Comparison, Error> {
    let baseline = project
        .baseline(name)
        .ok_or_else(|| Error::NoBaseline(name.to_owned()))?;
    Ok(compare_with(project, baseline))
}

/// The project compared with its latest baseline, if it has one.
pub fn compare_latest(project: &Project) -> Option<Comparison> {
    project.baselines.last().map(|b| compare_with(project, b))
}

pub fn compare_with(project: &Project, baseline: &Baseline) -> Comparison {
    let authorised: HashSet<&str> = project
        .changes
        .iter()
        .filter(|c| c.state.authorises())
        .flat_map(|c| c.affected.iter().map(|i| i.as_str()))
        .collect();

    let mut before: HashMap<&str, &Item> = HashMap::new();
    for item in &baseline.items {
        before.entry(item.id.as_str()).or_insert(item);
    }
    let mut now: HashMap<&str, &Item> = HashMap::new();
    for item in &project.items {
        now.entry(item.id.as_str()).or_insert(item);
    }

    let mut items = Vec::new();
    for item in &project.items {
        let id = item.id.as_str();
        // Only the first item with an identifier counts, as everywhere else.
        if now
            .get(id)
            .map(|n| !std::ptr::eq(*n, item))
            .unwrap_or(false)
        {
            continue;
        }
        match before.get(id) {
            None => items.push(ItemDelta {
                id: id.to_owned(),
                delta: Delta::Added,
                fields: Vec::new(),
                was_released: false,
                authorised: authorised.contains(id),
                state_changed: false,
            }),
            Some(old) => {
                let fields = changed_fields(old, item);
                let state_changed = old.state != item.state;
                if !fields.is_empty() || state_changed {
                    items.push(ItemDelta {
                        id: id.to_owned(),
                        delta: Delta::Modified,
                        fields,
                        was_released: old.state == State::Released,
                        authorised: authorised.contains(id),
                        state_changed,
                    });
                }
            }
        }
    }
    for item in &baseline.items {
        let id = item.id.as_str();
        if !now.contains_key(id) && before.get(id).is_some_and(|o| std::ptr::eq(*o, item)) {
            items.push(ItemDelta {
                id: id.to_owned(),
                delta: Delta::Removed,
                fields: Vec::new(),
                was_released: item.state == State::Released,
                authorised: authorised.contains(id),
                state_changed: false,
            });
        }
    }
    items.sort_by(|a, b| a.id.cmp(&b.id));

    let same = |a: &Link, b: &Link| {
        a.from == b.from && a.to == b.to && a.kind == b.kind && a.quantity == b.quantity
    };
    let mut links = Vec::new();
    for l in &project.links {
        if !baseline.links.iter().any(|b| same(b, l)) {
            links.push(delta_of(l, true));
        }
    }
    for b in &baseline.links {
        if !project.links.iter().any(|l| same(b, l)) {
            links.push(delta_of(b, false));
        }
    }
    links.sort_by(|a, b| (&a.from, &a.to, a.added).cmp(&(&b.from, &b.to, b.added)));
    Comparison {
        baseline: baseline.name.clone(),
        items,
        links,
    }
}

fn delta_of(l: &Link, added: bool) -> LinkDelta {
    LinkDelta {
        from: l.from.as_str().to_owned(),
        to: l.to.as_str().to_owned(),
        kind: l.kind,
        added,
    }
}

fn changed_fields(old: &Item, new: &Item) -> Vec<&'static str> {
    let mut out = Vec::new();
    if old.title != new.title {
        out.push("title");
    }
    if old.text != new.text {
        out.push("text");
    }
    if old.owner != new.owner {
        out.push("owner");
    }
    if old.tags != new.tags {
        out.push("tags");
    }
    if old.data != new.data {
        out.push("details");
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::option_map_unit_fn)]
    use super::*;
    use nexo_core::{ChangeState, Data, Kind};

    fn released() -> Project {
        let mut p = Project::new("t");
        let id = p.add_item(Kind::Requirement, "Mass under 5 kg").unwrap();
        p.item_mut(id.as_str()).map(|i| {
            i.text = "The mass shall be under 5 kg.".into();
            i.state = State::Released;
        });
        p.capture_baseline("v1", "2026-12-09").unwrap();
        p
    }

    #[test]
    fn an_untouched_project_matches_its_baseline() {
        let p = released();
        let c = compare(&p, "v1").unwrap();
        assert!(c.is_unchanged());
        assert!(compare(&p, "nope").is_err());
    }

    #[test]
    fn editing_a_released_item_without_a_change_is_uncontrolled() {
        let mut p = released();
        p.item_mut("REQ-001")
            .map(|i| i.text = "The mass shall be under 6 kg.".into());
        let c = compare_latest(&p).unwrap();
        let d = &c.items[0];
        assert_eq!(d.fields, vec!["text"]);
        assert!(d.is_uncontrolled());
        assert_eq!(c.uncontrolled().count(), 1);
    }

    #[test]
    fn an_approved_change_naming_the_item_makes_the_edit_legitimate() {
        let mut p = released();
        let id = nexo_core::Id::parse("REQ-001").unwrap();
        let ch = p.add_change("Relax mass", "customer asked", &[id]).unwrap();
        p.item_mut("REQ-001").map(|i| i.text = "changed".into());
        assert_eq!(
            compare_latest(&p).unwrap().uncontrolled().count(),
            1,
            "proposed does not authorise"
        );
        p.set_change_state(ch.as_str(), ChangeState::Approved)
            .unwrap();
        assert_eq!(compare_latest(&p).unwrap().uncontrolled().count(), 0);
    }

    #[test]
    fn reopening_for_review_alone_is_not_a_content_change() {
        let mut p = released();
        p.transition("REQ-001", State::InReview).unwrap();
        let c = compare_latest(&p).unwrap();
        assert_eq!(c.items.len(), 1);
        assert!(c.items[0].state_changed && c.items[0].fields.is_empty());
        assert!(!c.items[0].is_uncontrolled());
    }

    #[test]
    fn removing_a_released_item_and_changing_links_are_reported() {
        let mut p = released();
        p.items.clear();
        let c = compare_latest(&p).unwrap();
        assert_eq!(c.items[0].delta, Delta::Removed);
        assert!(c.items[0].is_uncontrolled());

        let mut p = released();
        let n = p.add_item(Kind::Part, "p").unwrap();
        p.add_link(Link::new(
            n,
            nexo_core::Id::parse("REQ-001").unwrap(),
            LinkKind::Satisfies,
        ))
        .unwrap();
        let c = compare_latest(&p).unwrap();
        assert_eq!(
            c.items.iter().filter(|d| d.delta == Delta::Added).count(),
            1
        );
        assert_eq!(c.links.len(), 1);
        assert!(c.links[0].added);
        let _ = Data::empty(Kind::Part);
    }
}
