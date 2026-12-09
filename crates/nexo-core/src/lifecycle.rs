// SPDX-License-Identifier: MIT OR Apache-2.0
//! The life cycle of an item: draft, review, released, obsolete.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::item::{Data, Item};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Draft,
    InReview,
    Released,
    Obsolete,
}

impl State {
    pub const ALL: [State; 4] = [
        State::Draft,
        State::InReview,
        State::Released,
        State::Obsolete,
    ];

    pub fn label(self) -> &'static str {
        match self {
            State::Draft => "Draft",
            State::InReview => "In review",
            State::Released => "Released",
            State::Obsolete => "Obsolete",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            State::Draft => "draft",
            State::InReview => "in_review",
            State::Released => "released",
            State::Obsolete => "obsolete",
        }
    }

    pub fn from_key(key: &str) -> Option<State> {
        State::ALL.iter().copied().find(|s| s.key() == key)
    }

    /// The states an item in this state may move to. A released item can be reopened for review
    /// (the comparison with the baselines then shows whether a change authorised it) or retired.
    pub fn transitions(self) -> &'static [State] {
        match self {
            State::Draft => &[State::InReview, State::Obsolete],
            State::InReview => &[State::Draft, State::Released, State::Obsolete],
            State::Released => &[State::InReview, State::Obsolete],
            State::Obsolete => &[State::Draft],
        }
    }

    pub fn can_go(self, to: State) -> bool {
        self.transitions().contains(&to)
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// Something an item lacks before it may be released.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocker {
    NoTitle,
    NoText,
    NoPartNumber,
    NoRevision,
    NoFailureMode,
    RatingOutOfRange,
    NoPath,
}

impl Blocker {
    pub fn label(&self) -> &'static str {
        match self {
            Blocker::NoTitle => "it has no title",
            Blocker::NoText => "it has no text",
            Blocker::NoPartNumber => "it has no part number",
            Blocker::NoRevision => "it has no revision",
            Blocker::NoFailureMode => "it names no failure mode",
            Blocker::RatingOutOfRange => "a rating is outside 1 to 10",
            Blocker::NoPath => "it names no file",
        }
    }
}

impl fmt::Display for Blocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What stops `item` from being released, from its own content alone. What the rest of the
/// project says (coverage, open changes) is the gate's business, in `nexo-analysis`.
pub fn release_blockers(item: &Item) -> Vec<Blocker> {
    let mut out = Vec::new();
    if item.title.trim().is_empty() {
        out.push(Blocker::NoTitle);
    }
    match &item.data {
        Data::Requirement(_) => {
            if item.text.trim().is_empty() {
                out.push(Blocker::NoText);
            }
        }
        Data::Part(p) => {
            if p.number.trim().is_empty() {
                out.push(Blocker::NoPartNumber);
            }
            if p.revision.trim().is_empty() {
                out.push(Blocker::NoRevision);
            }
        }
        Data::Verification(_) => {}
        Data::Risk(r) => {
            if r.failure_mode.trim().is_empty() {
                out.push(Blocker::NoFailureMode);
            }
            if !r.rating.is_valid() || r.residual.is_some_and(|x| !x.is_valid()) {
                out.push(Blocker::RatingOutOfRange);
            }
        }
        Data::Artifact(a) => {
            if a.path.trim().is_empty() {
                out.push(Blocker::NoPath);
            }
            if a.revision.trim().is_empty() {
                out.push(Blocker::NoRevision);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Id;
    use crate::item::{Artifact, Part, Requirement, Risk};

    #[test]
    fn the_graph_has_no_dead_ends_and_no_self_loops() {
        for s in State::ALL {
            assert!(!s.transitions().is_empty(), "{s}");
            assert!(!s.can_go(s), "{s} to itself");
            assert_eq!(State::from_key(s.key()), Some(s));
        }
        assert!(State::Draft.can_go(State::InReview));
        assert!(!State::Draft.can_go(State::Released), "review comes first");
        assert!(State::Released.can_go(State::Obsolete));
        assert!(!State::Obsolete.can_go(State::Released));
    }

    #[test]
    fn each_kind_names_what_it_lacks() {
        let id = |s: &str| Id::parse(s).unwrap();
        let req = Item::new(id("R-1"), "Mass", Data::Requirement(Requirement::default()));
        assert_eq!(release_blockers(&req), vec![Blocker::NoText]);
        let part = Item::new(id("P-1"), " ", Data::Part(Part::default()));
        assert_eq!(
            release_blockers(&part),
            vec![Blocker::NoTitle, Blocker::NoPartNumber, Blocker::NoRevision]
        );
        let art = Item::new(id("A-1"), "x", Data::Artifact(Artifact::default()));
        assert_eq!(
            release_blockers(&art),
            vec![Blocker::NoPath, Blocker::NoRevision]
        );
        let mut risk = Item::new(id("K-1"), "x", Data::Risk(Risk::default()));
        assert_eq!(release_blockers(&risk), vec![Blocker::NoFailureMode]);
        if let Data::Risk(r) = &mut risk.data {
            r.failure_mode = "short".into();
            r.rating.severity = 11;
        }
        assert_eq!(release_blockers(&risk), vec![Blocker::RatingOutOfRange]);
    }
}
