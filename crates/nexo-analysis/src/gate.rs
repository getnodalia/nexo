// SPDX-License-Identifier: MIT OR Apache-2.0
//! The release gate: whether the project is ready to be released as it stands, and if not,
//! everything that stands in the way.

use nexo_core::Project;
use serde::Serialize;

use crate::check::check;
use crate::coverage::{coverage, Summary};
use crate::finding::{Finding, Severity};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gate {
    /// No errors and no warnings. Notes (a verification still waiting) do not hold a release.
    pub ready: bool,
    pub errors: usize,
    pub warnings: usize,
    pub notes: usize,
    pub summary: Summary,
    /// Every finding, in the order `check` gives them.
    pub findings: Vec<Finding>,
}

pub fn gate(project: &Project) -> Gate {
    let findings = check(project);
    let count = |s: Severity| findings.iter().filter(|f| f.severity == s).count();
    let (errors, warnings, notes) = (
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info),
    );
    Gate {
        ready: errors == 0 && warnings == 0,
        errors,
        warnings,
        notes,
        summary: coverage(project).summary,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexo_core::Kind;

    #[test]
    fn an_empty_project_passes_and_a_gap_stops_it() {
        let mut p = Project::new("t");
        let g = gate(&p);
        assert!(g.ready);
        assert_eq!(g.summary.verified_percent(), 100.0);
        p.add_item(Kind::Requirement, "r").unwrap();
        let g = gate(&p);
        assert!(!g.ready);
        assert_eq!(g.warnings, 2);
        assert_eq!(g.errors, 0);
    }
}
