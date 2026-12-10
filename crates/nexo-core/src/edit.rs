// SPDX-License-Identifier: MIT OR Apache-2.0
//! Changing a project through operations that keep it consistent: every one checks what it is
//! asked, and a refused one leaves the project as it was.

use std::collections::HashSet;

use crate::error::Error;
use crate::id::Id;
use crate::item::{Data, Evidence, Item, Kind, Target};
use crate::lifecycle::{release_blockers, State};
use crate::limits::{clamp, MAX_BASELINES, MAX_CHANGES, MAX_ITEMS, MAX_LINKS, MAX_RUNS, MAX_TITLE};
use crate::link::{Link, LinkKind};
use crate::project::{Baseline, Change, ChangeState, Project};

/// The largest quantity a `Contains` link may hold.
const MAX_QUANTITY: f64 = 1.0e9;

impl Project {
    /// The identifier the next item of `kind` would get: the prefix and one more than the
    /// highest number in use, at least three digits (`REQ-007`).
    pub fn next_id(&self, kind: Kind) -> Id {
        self.next_with_prefix(kind.prefix())
    }

    /// The next free identifier under any prefix, among items and changes.
    pub fn next_with_prefix(&self, prefix: &str) -> Id {
        let used = self
            .items
            .iter()
            .map(|i| &i.id)
            .chain(self.changes.iter().map(|c| &c.id))
            .filter_map(|id| id.number(prefix))
            .max()
            .unwrap_or(0);
        let mut n = used.saturating_add(1);
        loop {
            let candidate = format!("{prefix}-{n:03}");
            match Id::parse(&candidate) {
                Ok(id)
                    if self.item(id.as_str()).is_none() && self.change(id.as_str()).is_none() =>
                {
                    return id
                }
                _ => n = n.saturating_add(1),
            }
        }
    }

    /// Add an empty item of `kind` with a fresh identifier, and return the identifier.
    pub fn add_item(&mut self, kind: Kind, title: &str) -> Result<Id, Error> {
        let id = self.next_id(kind);
        let mut item = Item::new(id.clone(), title, Data::empty(kind));
        item.clamp();
        self.insert_item(item)?;
        Ok(id)
    }

    /// Add `item`, whose identifier must be new.
    pub fn insert_item(&mut self, mut item: Item) -> Result<(), Error> {
        if self.items.len() >= MAX_ITEMS {
            return Err(Error::TooMany {
                what: "items",
                max: MAX_ITEMS,
            });
        }
        if self.item(item.id.as_str()).is_some() || self.change(item.id.as_str()).is_some() {
            return Err(Error::Duplicate(item.id.to_string()));
        }
        item.clamp();
        self.items.push(item);
        Ok(())
    }

    /// Set or clear the measurable target of a requirement.
    pub fn set_target(&mut self, requirement: &str, target: Option<Target>) -> Result<(), Error> {
        if target.as_ref().is_some_and(|t| !t.limit.is_finite()) {
            return Err(Error::BadQuantity(f64::NAN));
        }
        let item = self
            .item_mut(requirement)
            .ok_or_else(|| Error::NoItem(requirement.to_owned()))?;
        let Data::Requirement(r) = &mut item.data else {
            return Err(Error::WrongKind {
                item: requirement.to_owned(),
                expected: Kind::Requirement,
            });
        };
        r.target = target;
        item.clamp();
        Ok(())
    }

    /// Append a result to the evidence of a verification. A number that is not finite is
    /// refused, and a verification keeps at most [`MAX_RUNS`] runs.
    pub fn add_evidence(&mut self, verification: &str, evidence: Evidence) -> Result<(), Error> {
        if !evidence.value.is_finite() {
            return Err(Error::BadQuantity(evidence.value));
        }
        let item = self
            .item_mut(verification)
            .ok_or_else(|| Error::NoItem(verification.to_owned()))?;
        let Data::Verification(v) = &mut item.data else {
            return Err(Error::WrongKind {
                item: verification.to_owned(),
                expected: Kind::Verification,
            });
        };
        if v.runs.len() >= MAX_RUNS {
            return Err(Error::TooMany {
                what: "evidence runs",
                max: MAX_RUNS,
            });
        }
        v.runs.push(evidence);
        item.clamp();
        Ok(())
    }

    /// Remove an item with its links, and take it out of the changes that named it. Returns the
    /// item.
    pub fn remove_item(&mut self, id: &str) -> Result<Item, Error> {
        let at = self
            .items
            .iter()
            .position(|i| i.id.as_str() == id)
            .ok_or_else(|| Error::NoItem(id.to_owned()))?;
        let item = self.items.remove(at);
        self.links
            .retain(|l| l.from.as_str() != id && l.to.as_str() != id);
        for change in &mut self.changes {
            change.affected.retain(|a| a.as_str() != id);
        }
        Ok(item)
    }

    /// Add a link after checking the rules: both ends exist, the kinds fit, it is not a self
    /// link or a repeat, a quantity is sane, and a hierarchy link does not close a loop.
    pub fn add_link(&mut self, mut link: Link) -> Result<(), Error> {
        if self.links.len() >= MAX_LINKS {
            return Err(Error::TooMany {
                what: "links",
                max: MAX_LINKS,
            });
        }
        let from = self
            .item(link.from.as_str())
            .map(Item::kind)
            .ok_or_else(|| Error::NoItem(link.from.to_string()))?;
        let to = self
            .item(link.to.as_str())
            .map(Item::kind)
            .ok_or_else(|| Error::NoItem(link.to.to_string()))?;
        if link.from == link.to {
            return Err(Error::SelfLink(link.from.to_string()));
        }
        if !link.kind.allows(from, to) {
            return Err(Error::LinkNotAllowed {
                kind: link.kind,
                from,
                to,
            });
        }
        if self
            .links
            .iter()
            .any(|l| l.from == link.from && l.to == link.to && l.kind == link.kind)
        {
            return Err(Error::DuplicateLink {
                from: link.from.to_string(),
                to: link.to.to_string(),
            });
        }
        match (link.kind, link.quantity) {
            (LinkKind::Contains, Some(q)) if !(q.is_finite() && q > 0.0 && q <= MAX_QUANTITY) => {
                return Err(Error::BadQuantity(q));
            }
            (LinkKind::Contains, _) => {}
            // Only a containment holds a quantity.
            _ => link.quantity = None,
        }
        if link.kind.is_hierarchy() && self.reaches(link.kind, link.to.as_str(), link.from.as_str())
        {
            return Err(Error::Cycle(link.from.to_string()));
        }
        self.links.push(link);
        Ok(())
    }

    /// Whether following `kind` links from `start` arrives at `goal` (or `start` is `goal`).
    pub fn reaches(&self, kind: LinkKind, start: &str, goal: &str) -> bool {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            if at == goal {
                return true;
            }
            if !seen.insert(at) {
                continue;
            }
            stack.extend(
                self.links
                    .iter()
                    .filter(|l| l.kind == kind && l.from.as_str() == at)
                    .map(|l| l.to.as_str()),
            );
        }
        false
    }

    /// Remove the link of this kind between these two items. Returns whether there was one.
    pub fn remove_link(&mut self, from: &str, to: &str, kind: LinkKind) -> bool {
        let before = self.links.len();
        self.links
            .retain(|l| !(l.from.as_str() == from && l.to.as_str() == to && l.kind == kind));
        self.links.len() != before
    }

    /// Move an item along its life cycle. Releasing needs the item to be complete.
    pub fn transition(&mut self, id: &str, to: State) -> Result<(), Error> {
        let item = self
            .item_mut(id)
            .ok_or_else(|| Error::NoItem(id.to_owned()))?;
        if !item.state.can_go(to) {
            return Err(Error::Transition {
                item: id.to_owned(),
                from: item.state,
                to,
            });
        }
        if to == State::Released {
            let blockers = release_blockers(item);
            if !blockers.is_empty() {
                return Err(Error::Blocked {
                    item: id.to_owned(),
                    blockers,
                });
            }
        }
        item.state = to;
        Ok(())
    }

    /// Open an engineering change naming the items it will touch (unknown ones are refused).
    pub fn add_change(&mut self, title: &str, reason: &str, affected: &[Id]) -> Result<Id, Error> {
        if self.changes.len() >= MAX_CHANGES {
            return Err(Error::TooMany {
                what: "changes",
                max: MAX_CHANGES,
            });
        }
        for id in affected {
            if self.item(id.as_str()).is_none() {
                return Err(Error::NoItem(id.to_string()));
            }
        }
        let id = self.next_with_prefix("ECO");
        let mut title = title.to_owned();
        clamp(&mut title, MAX_TITLE);
        let mut seen = HashSet::new();
        let affected = affected
            .iter()
            .filter(|a| seen.insert((*a).clone()))
            .cloned()
            .collect();
        self.changes.push(Change {
            id: id.clone(),
            title,
            reason: reason.to_owned(),
            state: ChangeState::Proposed,
            affected,
        });
        Ok(id)
    }

    pub fn set_change_state(&mut self, id: &str, state: ChangeState) -> Result<(), Error> {
        let change = self
            .changes
            .iter_mut()
            .find(|c| c.id.as_str() == id)
            .ok_or_else(|| Error::NoChange(id.to_owned()))?;
        change.state = state;
        Ok(())
    }

    pub fn remove_change(&mut self, id: &str) -> Result<Change, Error> {
        let at = self
            .changes
            .iter()
            .position(|c| c.id.as_str() == id)
            .ok_or_else(|| Error::NoChange(id.to_owned()))?;
        Ok(self.changes.remove(at))
    }

    /// Freeze the project as a baseline called `name` (new, non-empty), dated `at`.
    pub fn capture_baseline(&mut self, name: &str, at: &str) -> Result<(), Error> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::BadId(String::new()));
        }
        if self.baseline(name).is_some() {
            return Err(Error::Duplicate(name.to_owned()));
        }
        if self.baselines.len() >= MAX_BASELINES {
            return Err(Error::TooMany {
                what: "baselines",
                max: MAX_BASELINES,
            });
        }
        let mut name = name.to_owned();
        clamp(&mut name, MAX_TITLE);
        self.baselines.push(Baseline {
            name,
            at: at.to_owned(),
            items: self.items.clone(),
            links: self.links.clone(),
        });
        Ok(())
    }

    pub fn remove_baseline(&mut self, name: &str) -> Result<Baseline, Error> {
        let at = self
            .baselines
            .iter()
            .position(|b| b.name == name)
            .ok_or_else(|| Error::NoBaseline(name.to_owned()))?;
        Ok(self.baselines.remove(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Part;

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn project() -> Project {
        let mut p = Project::new("Test");
        p.add_item(Kind::Requirement, "Mass").unwrap();
        p.add_item(Kind::Requirement, "Power").unwrap();
        p.add_item(Kind::Part, "Frame").unwrap();
        p.add_item(Kind::Part, "Bolt").unwrap();
        p.add_item(Kind::Verification, "Weigh").unwrap();
        p.add_item(Kind::Risk, "Crack").unwrap();
        p
    }

    #[test]
    fn identifiers_count_up_per_prefix_and_never_repeat() {
        let mut p = Project::new("t");
        assert_eq!(
            p.add_item(Kind::Requirement, "a").unwrap().as_str(),
            "REQ-001"
        );
        assert_eq!(
            p.add_item(Kind::Requirement, "b").unwrap().as_str(),
            "REQ-002"
        );
        assert_eq!(p.add_item(Kind::Part, "c").unwrap().as_str(), "PRT-001");
        p.remove_item("REQ-001").unwrap();
        // The highest number in use, not the count, decides.
        assert_eq!(
            p.add_item(Kind::Requirement, "d").unwrap().as_str(),
            "REQ-003"
        );
    }

    #[test]
    fn a_duplicate_identifier_is_refused() {
        let mut p = project();
        let again = Item::new(id("REQ-001"), "x", Data::empty(Kind::Requirement));
        assert_eq!(
            p.insert_item(again),
            Err(Error::Duplicate("REQ-001".into()))
        );
    }

    #[test]
    fn links_must_fit_the_kinds() {
        let mut p = project();
        let ok = Link::new(id("PRT-001"), id("REQ-001"), LinkKind::Satisfies);
        assert_eq!(p.add_link(ok.clone()), Ok(()));
        assert!(matches!(p.add_link(ok), Err(Error::DuplicateLink { .. })));
        let wrong = Link::new(id("REQ-001"), id("PRT-001"), LinkKind::Satisfies);
        assert!(matches!(
            p.add_link(wrong),
            Err(Error::LinkNotAllowed { .. })
        ));
        let missing = Link::new(id("REQ-001"), id("REQ-099"), LinkKind::DerivesFrom);
        assert_eq!(p.add_link(missing), Err(Error::NoItem("REQ-099".into())));
        let own = Link::new(id("REQ-001"), id("REQ-001"), LinkKind::DerivesFrom);
        assert!(matches!(p.add_link(own), Err(Error::SelfLink(_))));
    }

    #[test]
    fn hierarchies_cannot_loop() {
        let mut p = project();
        p.add_item(Kind::Requirement, "Third").unwrap();
        let d = |a: &str, b: &str| Link::new(id(a), id(b), LinkKind::DerivesFrom);
        p.add_link(d("REQ-002", "REQ-001")).unwrap();
        p.add_link(d("REQ-003", "REQ-002")).unwrap();
        assert!(matches!(
            p.add_link(d("REQ-001", "REQ-003")),
            Err(Error::Cycle(_))
        ));
        assert!(matches!(
            p.add_link(d("REQ-001", "REQ-002")),
            Err(Error::Cycle(_))
        ));
        // A diamond is not a loop.
        p.add_link(d("REQ-003", "REQ-001")).unwrap();
    }

    #[test]
    fn a_containment_has_a_sane_quantity_and_other_links_have_none() {
        let mut p = project();
        let c =
            |q: f64| Link::new(id("PRT-001"), id("PRT-002"), LinkKind::Contains).with_quantity(q);
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 2.0e9] {
            assert!(
                matches!(p.add_link(c(bad)), Err(Error::BadQuantity(_))),
                "{bad}"
            );
        }
        p.add_link(c(8.0)).unwrap();
        let sat = Link::new(id("PRT-001"), id("REQ-001"), LinkKind::Satisfies).with_quantity(5.0);
        p.add_link(sat).unwrap();
        assert_eq!(p.links.last().and_then(|l| l.quantity), None);
    }

    #[test]
    fn removing_an_item_removes_its_links_and_mentions() {
        let mut p = project();
        p.add_link(Link::new(id("PRT-001"), id("REQ-001"), LinkKind::Satisfies))
            .unwrap();
        p.add_change(
            "Stiffer frame",
            "crack",
            &[id("PRT-001"), id("PRT-001"), id("REQ-001")],
        )
        .unwrap();
        assert_eq!(p.changes[0].affected.len(), 2, "repeats collapse");
        p.remove_item("PRT-001").unwrap();
        assert!(p.links.is_empty());
        assert_eq!(p.changes[0].affected, vec![id("REQ-001")]);
        assert!(matches!(p.remove_item("PRT-001"), Err(Error::NoItem(_))));
    }

    #[test]
    fn a_transition_follows_the_graph_and_release_needs_completeness() {
        let mut p = project();
        assert!(matches!(
            p.transition("PRT-001", State::Released),
            Err(Error::Transition { .. })
        ));
        p.transition("PRT-001", State::InReview).unwrap();
        match p.transition("PRT-001", State::Released) {
            Err(Error::Blocked { blockers, .. }) => assert_eq!(blockers.len(), 2),
            other => panic!("{other:?}"),
        }
        if let Some(Data::Part(part)) = p.item_mut("PRT-001").map(|i| &mut i.data) {
            *part = Part {
                number: "FR-1".into(),
                revision: "A".into(),
                ..Part::default()
            };
        }
        p.transition("PRT-001", State::Released).unwrap();
        assert_eq!(p.item("PRT-001").map(|i| i.state), Some(State::Released));
        assert_eq!(
            p.transition("NOPE", State::Draft),
            Err(Error::NoItem("NOPE".into()))
        );
    }

    #[test]
    fn changes_get_eco_numbers_and_refuse_unknown_items() {
        let mut p = project();
        let first = p.add_change("a", "", &[]).unwrap();
        let second = p.add_change("b", "", &[id("REQ-001")]).unwrap();
        assert_eq!((first.as_str(), second.as_str()), ("ECO-001", "ECO-002"));
        assert!(p.add_change("c", "", &[id("REQ-404")]).is_err());
        p.set_change_state("ECO-002", ChangeState::Approved)
            .unwrap();
        assert!(p.change("ECO-002").is_some_and(|c| c.state.authorises()));
        assert!(p.set_change_state("ECO-9", ChangeState::Approved).is_err());
    }

    #[test]
    fn a_baseline_is_a_copy_that_later_edits_do_not_reach() {
        let mut p = project();
        p.capture_baseline("PDR", "2026-12-09").unwrap();
        assert_eq!(
            p.capture_baseline("PDR", "2026-12-10"),
            Err(Error::Duplicate("PDR".into()))
        );
        assert!(p.capture_baseline("  ", "x").is_err());
        if let Some(i) = p.item_mut("REQ-001") {
            i.title = "Changed".into();
        }
        let base = p.baseline("PDR").unwrap();
        assert_eq!(
            base.items
                .iter()
                .find(|i| i.id.as_str() == "REQ-001")
                .map(|i| i.title.as_str()),
            Some("Mass")
        );
        assert!(p.remove_baseline("PDR").is_ok());
        assert!(p.remove_baseline("PDR").is_err());
    }
}
