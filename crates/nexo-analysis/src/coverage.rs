// SPDX-License-Identifier: MIT OR Apache-2.0
//! Requirement coverage and the verification matrix: which requirements something satisfies,
//! which something verifies, and what the verifications say.

use nexo_core::{Kind, LinkKind, Method, Outcome, Priority, Project};
use serde::Serialize;

use crate::index::Index;

/// Where a requirement stands on verification, worst news first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A verification of it failed.
    Failed,
    /// Nothing verifies it.
    NotVerified,
    /// Its verifications have no result yet.
    Pending,
    /// Every verification passed or was waived, and there is at least one.
    Verified,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Failed => "Failed",
            Status::NotVerified => "Not verified",
            Status::Pending => "Pending",
            Status::Verified => "Verified",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub method: Method,
    /// Whether it counts towards the totals: a "won't" requirement does not.
    pub required: bool,
    /// Parts and files that satisfy it, directly.
    pub satisfied_by: Vec<String>,
    /// Requirements derived from it.
    pub children: Vec<String>,
    /// Verifications of it.
    pub verified_by: Vec<String>,
    pub status: Status,
}

impl Row {
    /// Satisfied by something, or broken down into requirements that are.
    pub fn is_satisfied(&self) -> bool {
        !self.satisfied_by.is_empty() || !self.children.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Summary {
    pub requirements: usize,
    pub satisfied: usize,
    pub verified: usize,
    pub failed: usize,
    pub pending: usize,
    pub not_verified: usize,
}

impl Summary {
    /// Share of requirements that are verified, 0 to 100; 100 for a project with none.
    pub fn verified_percent(&self) -> f64 {
        percent(self.verified, self.requirements)
    }

    pub fn satisfied_percent(&self) -> f64 {
        percent(self.satisfied, self.requirements)
    }
}

fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        100.0
    } else {
        part as f64 * 100.0 / whole as f64
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Coverage {
    pub rows: Vec<Row>,
    pub summary: Summary,
}

/// The coverage of every requirement that is not obsolete, in project order.
pub fn coverage(project: &Project) -> Coverage {
    let index = Index::new(project);
    let mut rows = Vec::new();
    let mut summary = Summary::default();
    for item in &project.items {
        let Some(req) = item.requirement() else {
            continue;
        };
        if !index.is_live(item.id.as_str()) {
            continue;
        }
        let id = item.id.as_str();
        let live = |ids: Vec<&nexo_core::Link>, end_from: bool| -> Vec<String> {
            ids.into_iter()
                .map(|l| {
                    if end_from {
                        l.from.as_str()
                    } else {
                        l.to.as_str()
                    }
                })
                .filter(|other| index.is_live(other))
                .map(str::to_owned)
                .collect()
        };
        let mut satisfied_by = live(index.inbound(id, LinkKind::Satisfies).collect(), true);
        let mut children = live(index.inbound(id, LinkKind::DerivesFrom).collect(), true);
        let mut verified_by = live(index.inbound(id, LinkKind::Verifies).collect(), true);
        for list in [&mut satisfied_by, &mut children, &mut verified_by] {
            list.sort();
            list.dedup();
        }
        let status = status_of(&index, &verified_by);
        let required = req.priority != Priority::Wont;
        if required {
            summary.requirements += 1;
            let row_satisfied = !satisfied_by.is_empty() || !children.is_empty();
            summary.satisfied += usize::from(row_satisfied);
            match status {
                Status::Verified => summary.verified += 1,
                Status::Failed => summary.failed += 1,
                Status::Pending => summary.pending += 1,
                Status::NotVerified => summary.not_verified += 1,
            }
        }
        rows.push(Row {
            id: id.to_owned(),
            title: item.title.clone(),
            method: req.method,
            required,
            satisfied_by,
            children,
            verified_by,
            status,
        });
    }
    Coverage { rows, summary }
}

fn status_of(index: &Index<'_>, verifications: &[String]) -> Status {
    let mut any = false;
    let mut pending = false;
    for id in verifications {
        let Some(v) = index.item(id).and_then(|i| i.verification()) else {
            continue;
        };
        any = true;
        match v.outcome {
            Outcome::Fail => return Status::Failed,
            Outcome::Pending => pending = true,
            Outcome::Pass | Outcome::Waived => {}
        }
    }
    match (any, pending) {
        (false, _) => Status::NotVerified,
        (true, true) => Status::Pending,
        (true, false) => Status::Verified,
    }
}

/// Whether the project has any requirement at all, for the empty states.
pub fn has_requirements(project: &Project) -> bool {
    project.items.iter().any(|i| i.kind() == Kind::Requirement)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::option_map_unit_fn)]
    use super::*;
    use nexo_core::{Data, Link, State};

    fn project() -> Project {
        let mut p = Project::new("t");
        for _ in 0..3 {
            let _ = p.add_item(Kind::Requirement, "r");
        }
        let _ = p.add_item(Kind::Part, "p");
        let _ = p.add_item(Kind::Verification, "v1");
        let _ = p.add_item(Kind::Verification, "v2");
        p
    }

    fn link(p: &mut Project, from: &str, to: &str, kind: LinkKind) {
        let l = Link::new(
            nexo_core::Id::parse(from).unwrap(),
            nexo_core::Id::parse(to).unwrap(),
            kind,
        );
        p.add_link(l).unwrap();
    }

    #[test]
    fn status_is_the_worst_verification_and_totals_follow() {
        let mut p = project();
        link(&mut p, "PRT-001", "REQ-001", LinkKind::Satisfies);
        link(&mut p, "VER-001", "REQ-001", LinkKind::Verifies);
        link(&mut p, "VER-002", "REQ-002", LinkKind::Verifies);
        if let Some(Data::Verification(v)) = p.item_mut("VER-001").map(|i| &mut i.data) {
            v.outcome = Outcome::Pass;
        }
        if let Some(Data::Verification(v)) = p.item_mut("VER-002").map(|i| &mut i.data) {
            v.outcome = Outcome::Fail;
        }
        let c = coverage(&p);
        let by = |id: &str| c.rows.iter().find(|r| r.id == id).unwrap().status;
        assert_eq!(by("REQ-001"), Status::Verified);
        assert_eq!(by("REQ-002"), Status::Failed);
        assert_eq!(by("REQ-003"), Status::NotVerified);
        assert_eq!(c.summary.requirements, 3);
        assert_eq!(c.summary.satisfied, 1);
        assert_eq!(c.summary.verified, 1);
        assert_eq!(c.summary.failed, 1);
        assert_eq!(c.summary.not_verified, 1);
        assert!((c.summary.verified_percent() - 100.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn waived_counts_as_verified_and_pending_does_not() {
        let mut p = project();
        link(&mut p, "VER-001", "REQ-001", LinkKind::Verifies);
        link(&mut p, "VER-002", "REQ-001", LinkKind::Verifies);
        if let Some(Data::Verification(v)) = p.item_mut("VER-001").map(|i| &mut i.data) {
            v.outcome = Outcome::Waived;
        }
        assert_eq!(coverage(&p).rows[0].status, Status::Pending);
        if let Some(Data::Verification(v)) = p.item_mut("VER-002").map(|i| &mut i.data) {
            v.outcome = Outcome::Pass;
        }
        assert_eq!(coverage(&p).rows[0].status, Status::Verified);
    }

    #[test]
    fn obsolete_items_and_wont_requirements_are_left_out_of_the_totals() {
        let mut p = project();
        link(&mut p, "VER-001", "REQ-001", LinkKind::Verifies);
        if let Some(Data::Verification(v)) = p.item_mut("VER-001").map(|i| &mut i.data) {
            v.outcome = Outcome::Pass;
        }
        p.item_mut("VER-001").map(|i| i.state = State::Obsolete);
        assert_eq!(
            coverage(&p).rows[0].status,
            Status::NotVerified,
            "an obsolete verification proves nothing"
        );
        p.item_mut("REQ-002").map(|i| i.state = State::Obsolete);
        if let Some(Data::Requirement(r)) = p.item_mut("REQ-003").map(|i| &mut i.data) {
            r.priority = Priority::Wont;
        }
        let c = coverage(&p);
        assert_eq!(c.rows.len(), 2);
        assert_eq!(c.summary.requirements, 1);
    }

    #[test]
    fn an_empty_project_is_fully_covered_by_convention() {
        let c = coverage(&Project::new("x"));
        assert!(c.rows.is_empty());
        assert_eq!(c.summary.verified_percent(), 100.0);
        assert!(!has_requirements(&Project::new("x")));
    }
}
