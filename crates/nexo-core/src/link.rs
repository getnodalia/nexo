// SPDX-License-Identifier: MIT OR Apache-2.0
//! Typed links between items: how requirements, parts, tests and risks relate.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::id::Id;
use crate::item::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// A requirement refines a parent requirement.
    DerivesFrom,
    /// A part or an artifact meets a requirement.
    Satisfies,
    /// A verification checks a requirement.
    Verifies,
    /// A requirement, part or artifact reduces a risk.
    Mitigates,
    /// An assembly contains a part, a number of times.
    Contains,
    /// Any item points at a file made in another app.
    References,
}

impl LinkKind {
    pub const ALL: [LinkKind; 6] = [
        LinkKind::DerivesFrom,
        LinkKind::Satisfies,
        LinkKind::Verifies,
        LinkKind::Mitigates,
        LinkKind::Contains,
        LinkKind::References,
    ];

    /// The verb as the interface reads it left to right ("PRT-003 satisfies REQ-001").
    pub fn label(self) -> &'static str {
        match self {
            LinkKind::DerivesFrom => "derives from",
            LinkKind::Satisfies => "satisfies",
            LinkKind::Verifies => "verifies",
            LinkKind::Mitigates => "mitigates",
            LinkKind::Contains => "contains",
            LinkKind::References => "references",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            LinkKind::DerivesFrom => "derives_from",
            LinkKind::Satisfies => "satisfies",
            LinkKind::Verifies => "verifies",
            LinkKind::Mitigates => "mitigates",
            LinkKind::Contains => "contains",
            LinkKind::References => "references",
        }
    }

    pub fn from_key(key: &str) -> Option<LinkKind> {
        LinkKind::ALL.iter().copied().find(|k| k.key() == key)
    }

    /// Whether a link of this kind may go from an item of kind `from` to one of kind `to`.
    pub fn allows(self, from: Kind, to: Kind) -> bool {
        match self {
            LinkKind::DerivesFrom => from == Kind::Requirement && to == Kind::Requirement,
            LinkKind::Satisfies => {
                matches!(from, Kind::Part | Kind::Artifact) && to == Kind::Requirement
            }
            LinkKind::Verifies => from == Kind::Verification && to == Kind::Requirement,
            LinkKind::Mitigates => {
                matches!(from, Kind::Requirement | Kind::Part | Kind::Artifact) && to == Kind::Risk
            }
            LinkKind::Contains => from == Kind::Part && to == Kind::Part,
            LinkKind::References => from != Kind::Artifact && to == Kind::Artifact,
        }
    }

    /// Whether following these links can loop, so a new one must not close a cycle.
    pub fn is_hierarchy(self) -> bool {
        matches!(self, LinkKind::DerivesFrom | LinkKind::Contains)
    }
}

impl fmt::Display for LinkKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub from: Id,
    pub to: Id,
    pub kind: LinkKind,
    /// How many of `to` one `from` holds (only `Contains` links use it; absent means 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
}

impl Link {
    pub fn new(from: Id, to: Id, kind: LinkKind) -> Link {
        Link {
            from,
            to,
            kind,
            quantity: None,
        }
    }

    pub fn with_quantity(mut self, quantity: f64) -> Link {
        self.quantity = Some(quantity);
        self
    }

    /// The quantity of a `Contains` link: 1 when none is given.
    pub fn count(&self) -> f64 {
        self.quantity.unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_link_kind_allows_something_and_not_everything() {
        for kind in LinkKind::ALL {
            let allowed = Kind::ALL
                .iter()
                .flat_map(|a| Kind::ALL.iter().map(move |b| (*a, *b)))
                .filter(|(a, b)| kind.allows(*a, *b))
                .count();
            assert!(allowed > 0, "{kind}");
            assert!(allowed < Kind::ALL.len() * Kind::ALL.len(), "{kind}");
            assert_eq!(LinkKind::from_key(kind.key()), Some(kind));
        }
    }

    #[test]
    fn the_rules_read_the_way_engineers_say_them() {
        assert!(LinkKind::Satisfies.allows(Kind::Part, Kind::Requirement));
        assert!(!LinkKind::Satisfies.allows(Kind::Requirement, Kind::Part));
        assert!(LinkKind::Verifies.allows(Kind::Verification, Kind::Requirement));
        assert!(!LinkKind::Verifies.allows(Kind::Part, Kind::Requirement));
        assert!(LinkKind::Contains.allows(Kind::Part, Kind::Part));
        assert!(LinkKind::References.allows(Kind::Part, Kind::Artifact));
        assert!(!LinkKind::References.allows(Kind::Artifact, Kind::Artifact));
    }

    #[test]
    fn a_link_without_quantity_counts_one_and_is_not_written_with_one() {
        let a = Id::parse("A-1").unwrap();
        let b = Id::parse("B-1").unwrap();
        let link = Link::new(a, b, LinkKind::Contains);
        assert_eq!(link.count(), 1.0);
        assert!(!serde_json::to_string(&link).unwrap().contains("quantity"));
        assert_eq!(link.with_quantity(4.0).count(), 4.0);
    }
}
