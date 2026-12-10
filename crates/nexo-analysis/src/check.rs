// SPDX-License-Identifier: MIT OR Apache-2.0
//! The checks: everything wrong or missing that the project can tell about itself.

use std::collections::{HashMap, HashSet};

use nexo_core::lifecycle::release_blockers;
use nexo_core::{Blocker, Data, Kind, LinkKind, Priority, Project, State};

use crate::baseline::compare_latest;
use crate::coverage::{coverage, Status};
use crate::evidence::{verdicts, Judgement};
use crate::finding::{Finding, Rule};
use crate::fmea::is_high;
use crate::index::Index;

/// Check `project` and return what was found: errors first, then warnings, then notes, each
/// group in rule and identifier order so the same project always reads the same.
pub fn check(project: &Project) -> Vec<Finding> {
    let index = Index::new(project);
    let mut out = Vec::new();
    identifiers(project, &mut out);
    links(project, &index, &mut out);
    cycles(project, &mut out);
    changes(project, &index, &mut out);
    items(project, &index, &mut out);
    requirements(project, &index, &mut out);
    risks(project, &index, &mut out);
    control(project, &mut out);
    out.sort_by(|a, b| (a.severity, a.rule, &a.args).cmp(&(b.severity, b.rule, &b.args)));
    out.dedup();
    out
}

fn identifiers(project: &Project, out: &mut Vec<Finding>) {
    let mut seen = HashSet::new();
    let mut said = HashSet::new();
    for item in &project.items {
        let id = item.id.as_str();
        if !seen.insert(id) && said.insert(id) {
            out.push(Finding::new(Rule::DuplicateId, &[id]));
        }
    }
}

fn links(project: &Project, index: &Index<'_>, out: &mut Vec<Finding>) {
    let mut seen = HashSet::new();
    for link in &project.links {
        let (from, to) = (link.from.as_str(), link.to.as_str());
        if from == to {
            out.push(Finding::new(Rule::SelfLink, &[from]));
            continue;
        }
        if !seen.insert((from, to, link.kind)) {
            out.push(Finding::new(Rule::DuplicateLink, &[from, to]));
        }
        let (a, b) = (index.item(from), index.item(to));
        let (Some(a), Some(b)) = (a, b) else {
            out.push(Finding::new(Rule::DanglingLink, &[from, to]));
            continue;
        };
        if !link.kind.allows(a.kind(), b.kind()) {
            out.push(Finding::new(Rule::LinkNotAllowed, &[from, to]));
        }
        if link.kind == LinkKind::Contains {
            if let Some(q) = link.quantity {
                if !(q.is_finite() && q > 0.0) {
                    out.push(Finding::new(Rule::BadQuantity, &[to, from]));
                }
            }
        }
        if a.state != State::Obsolete && b.state == State::Obsolete {
            out.push(Finding::new(Rule::LinksToObsolete, &[from, to]));
        }
    }
}

/// Items on a loop of `DerivesFrom` or `Contains` links, one finding per loop.
fn cycles(project: &Project, out: &mut Vec<Finding>) {
    let mut ids: Vec<&str> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for item in &project.items {
        let id = item.id.as_str();
        if !at.contains_key(id) {
            at.insert(id, ids.len());
            ids.push(id);
        }
    }
    for kind in LinkKind::ALL.into_iter().filter(|k| k.is_hierarchy()) {
        let mut adj = vec![Vec::new(); ids.len()];
        for link in project.links.iter().filter(|l| l.kind == kind) {
            if let (Some(&a), Some(&b)) = (at.get(link.from.as_str()), at.get(link.to.as_str())) {
                if a != b {
                    if let Some(list) = adj.get_mut(a) {
                        list.push(b);
                    }
                }
            }
        }
        for component in loops(&adj) {
            if let Some(first) = component.iter().filter_map(|n| ids.get(*n)).min() {
                out.push(Finding::new(Rule::Cycle, &[first]));
            }
        }
    }
}

/// Strongly connected components with more than one node (iterative Tarjan: no recursion, so a
/// deep chain in a hostile file cannot overflow the stack).
fn loops(adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = adj.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut counter = 0;
    let mut found = Vec::new();
    for root in 0..n {
        if index.get(root).copied() != Some(usize::MAX) {
            continue;
        }
        let mut call: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(&(v, edge)) = call.last() {
            if edge == 0 {
                if let (Some(i), Some(l), Some(s)) =
                    (index.get_mut(v), low.get_mut(v), on_stack.get_mut(v))
                {
                    *i = counter;
                    *l = counter;
                    *s = true;
                }
                counter += 1;
                stack.push(v);
            }
            let next = adj.get(v).and_then(|l| l.get(edge)).copied();
            if let Some(top) = call.last_mut() {
                top.1 += 1;
            }
            match next {
                Some(w) => {
                    if index.get(w).copied() == Some(usize::MAX) {
                        call.push((w, 0));
                    } else if on_stack.get(w).copied().unwrap_or(false) {
                        let iw = index.get(w).copied().unwrap_or(0);
                        if let Some(l) = low.get_mut(v) {
                            *l = (*l).min(iw);
                        }
                    }
                }
                None => {
                    call.pop();
                    let (lv, iv) = (
                        low.get(v).copied().unwrap_or(0),
                        index.get(v).copied().unwrap_or(0),
                    );
                    if lv == iv {
                        let mut component = Vec::new();
                        while let Some(w) = stack.pop() {
                            if let Some(s) = on_stack.get_mut(w) {
                                *s = false;
                            }
                            component.push(w);
                            if w == v {
                                break;
                            }
                        }
                        if component.len() > 1 {
                            found.push(component);
                        }
                    }
                    if let Some(&(parent, _)) = call.last() {
                        if let Some(l) = low.get_mut(parent) {
                            *l = (*l).min(lv);
                        }
                    }
                }
            }
        }
    }
    found
}

fn changes(project: &Project, index: &Index<'_>, out: &mut Vec<Finding>) {
    for change in &project.changes {
        for id in &change.affected {
            if index.item(id.as_str()).is_none() {
                out.push(Finding::new(
                    Rule::ChangeNamesMissingItem,
                    &[change.id.as_str(), id.as_str()],
                ));
            }
        }
        if matches!(
            change.state,
            nexo_core::ChangeState::Proposed | nexo_core::ChangeState::Approved
        ) {
            out.push(Finding::new(Rule::ChangeOpen, &[change.id.as_str()]));
        }
    }
}

fn items(project: &Project, index: &Index<'_>, out: &mut Vec<Finding>) {
    let mut numbers: HashMap<(String, String), &str> = HashMap::new();
    for item in &project.items {
        let id = item.id.as_str();
        if item.state == State::Released {
            for blocker in release_blockers(item) {
                let rule = match blocker {
                    Blocker::NoTitle => Rule::ReleasedNoTitle,
                    Blocker::NoText => Rule::ReleasedNoText,
                    Blocker::NoPartNumber => Rule::ReleasedNoPartNumber,
                    Blocker::NoRevision => Rule::ReleasedNoRevision,
                    Blocker::NoFailureMode => Rule::ReleasedNoFailureMode,
                    Blocker::NoPath => Rule::ReleasedNoPath,
                    // Reported for every risk, released or not.
                    Blocker::RatingOutOfRange => continue,
                };
                out.push(Finding::new(rule, &[id]));
            }
        }
        if let Data::Part(p) = &item.data {
            if index.is_live(id) && !p.number.trim().is_empty() {
                let key = (p.number.trim().to_owned(), p.revision.trim().to_owned());
                if let Some(first) = numbers.get(&key) {
                    if *first != id {
                        out.push(Finding::new(Rule::DuplicatePartNumber, &[first, id]));
                    }
                } else {
                    numbers.insert(key, id);
                }
            }
        }
    }
}

fn requirements(project: &Project, index: &Index<'_>, out: &mut Vec<Finding>) {
    let cov = coverage(project);
    for row in cov.rows.iter().filter(|r| r.required) {
        if !row.is_satisfied() {
            out.push(Finding::new(Rule::RequirementNotSatisfied, &[&row.id]));
        }
        // A requirement broken down into children is verified through them.
        let decomposed = !row.children.is_empty();
        match row.status {
            Status::NotVerified if !decomposed => {
                out.push(Finding::new(Rule::RequirementNotVerified, &[&row.id]));
            }
            _ => {}
        }
    }
    for item in &project.items {
        let Some(v) = item.verification() else {
            continue;
        };
        if !index.is_live(item.id.as_str()) {
            continue;
        }
        let id = item.id.as_str();
        match v.outcome {
            nexo_core::Outcome::Fail => out.push(Finding::new(Rule::VerificationFailed, &[id])),
            nexo_core::Outcome::Pending => out.push(Finding::new(Rule::VerificationPending, &[id])),
            _ => {}
        }
    }
    let _ = Priority::Must;
    evidence(project, index, out);
}

/// What the recorded evidence says about the targets of the requirements.
fn evidence(project: &Project, index: &Index<'_>, out: &mut Vec<Finding>) {
    for v in verdicts(project) {
        if !index.is_live(&v.verification) {
            continue;
        }
        let args = [v.verification.as_str(), v.requirement.as_str()];
        match v.judgement {
            Judgement::Violates => out.push(Finding::new(Rule::EvidenceViolatesTarget, &args)),
            Judgement::OtherQuantity | Judgement::OtherUnit => {
                out.push(Finding::new(Rule::EvidenceNotComparable, &args));
            }
            Judgement::Meets => {}
        }
        if v.cautioned {
            out.push(Finding::new(Rule::EvidenceCautioned, &[&v.verification]));
        }
    }
    for item in &project.items {
        let Some(v) = item.verification() else {
            continue;
        };
        if v.outcome != nexo_core::Outcome::Pass
            || !v.runs.is_empty()
            || !index.is_live(item.id.as_str())
        {
            continue;
        }
        let with_target = project
            .links_from(item.id.as_str())
            .filter(|l| l.kind == LinkKind::Verifies)
            .find(|l| {
                project
                    .item(l.to.as_str())
                    .and_then(|r| r.requirement())
                    .is_some_and(|r| r.target.is_some())
            });
        if let Some(l) = with_target {
            out.push(Finding::new(
                Rule::PassWithoutEvidence,
                &[item.id.as_str(), l.to.as_str()],
            ));
        }
    }
}

fn risks(project: &Project, index: &Index<'_>, out: &mut Vec<Finding>) {
    for item in &project.items {
        let Data::Risk(r) = &item.data else { continue };
        let id = item.id.as_str();
        if !r.rating.is_valid() || r.residual.is_some_and(|x| !x.is_valid()) {
            out.push(Finding::new(Rule::RatingOutOfRange, &[id]));
            continue;
        }
        if !index.is_live(id) {
            continue;
        }
        let mitigated = index
            .inbound(id, LinkKind::Mitigates)
            .any(|l| index.is_live(l.from.as_str()));
        if is_high(&r.rating) && r.action.trim().is_empty() && !mitigated {
            out.push(Finding::new(Rule::RiskUnmitigated, &[id]));
        }
        if r.residual.is_some_and(|x| is_high(&x)) {
            out.push(Finding::new(Rule::RiskStillHigh, &[id]));
        }
    }
    let _ = Kind::Risk;
}

fn control(project: &Project, out: &mut Vec<Finding>) {
    if let Some(cmp) = compare_latest(project) {
        for d in cmp.uncontrolled() {
            out.push(Finding::new(
                Rule::UncontrolledChange,
                &[&d.id, &cmp.baseline],
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::option_map_unit_fn)]
    use super::*;
    use nexo_core::{Id, Link, Outcome};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn rules(p: &Project) -> Vec<Rule> {
        check(p).iter().map(|f| f.rule).collect()
    }

    #[test]
    fn a_lone_requirement_is_neither_satisfied_nor_verified() {
        let mut p = Project::new("t");
        p.add_item(Kind::Requirement, "r").unwrap();
        assert_eq!(
            rules(&p),
            vec![Rule::RequirementNotSatisfied, Rule::RequirementNotVerified]
        );
        assert!(check(&Project::new("empty")).is_empty());
    }

    #[test]
    fn hostile_links_are_each_named() {
        let mut p = Project::new("t");
        p.add_item(Kind::Requirement, "r").unwrap();
        p.add_item(Kind::Part, "p").unwrap();
        p.links
            .push(Link::new(id("PRT-001"), id("PRT-001"), LinkKind::Contains));
        p.links
            .push(Link::new(id("PRT-001"), id("GHOST"), LinkKind::Satisfies));
        p.links
            .push(Link::new(id("REQ-001"), id("PRT-001"), LinkKind::Satisfies));
        p.links
            .push(Link::new(id("PRT-001"), id("REQ-001"), LinkKind::Satisfies));
        p.links
            .push(Link::new(id("PRT-001"), id("REQ-001"), LinkKind::Satisfies));
        let r = rules(&p);
        for rule in [
            Rule::SelfLink,
            Rule::DanglingLink,
            Rule::LinkNotAllowed,
            Rule::DuplicateLink,
        ] {
            assert!(r.contains(&rule), "{rule:?} in {r:?}");
        }
        assert_eq!(
            check(&p)[0].severity,
            crate::Severity::Error,
            "errors come first"
        );
    }

    #[test]
    fn a_loop_is_reported_once_even_in_a_long_chain() {
        let mut p = Project::new("t");
        for _ in 0..4 {
            p.add_item(Kind::Requirement, "r").unwrap();
        }
        for (a, b) in [
            ("REQ-001", "REQ-002"),
            ("REQ-002", "REQ-003"),
            ("REQ-003", "REQ-001"),
            ("REQ-004", "REQ-001"),
        ] {
            p.links.push(Link::new(id(a), id(b), LinkKind::DerivesFrom));
        }
        let loops: Vec<_> = check(&p)
            .into_iter()
            .filter(|f| f.rule == Rule::Cycle)
            .collect();
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].args, vec!["REQ-001".to_owned()]);
    }

    #[test]
    fn a_very_deep_chain_does_not_overflow_the_stack() {
        let mut p = Project::new("t");
        let n = 20_000;
        for i in 0..n {
            let mut item =
                nexo_core::Item::new(id(&format!("R-{i}")), "r", Data::empty(Kind::Requirement));
            item.state = State::Draft;
            p.items.push(item);
        }
        for i in 1..n {
            p.links.push(Link::new(
                id(&format!("R-{i}")),
                id(&format!("R-{}", i - 1)),
                LinkKind::DerivesFrom,
            ));
        }
        assert!(!check(&p).iter().any(|f| f.rule == Rule::Cycle));
    }

    #[test]
    fn verification_results_and_high_risks_are_flagged() {
        let mut p = Project::new("t");
        p.add_item(Kind::Requirement, "r").unwrap();
        p.add_item(Kind::Verification, "v").unwrap();
        p.add_item(Kind::Risk, "k").unwrap();
        p.add_link(Link::new(id("VER-001"), id("REQ-001"), LinkKind::Verifies))
            .unwrap();
        assert!(rules(&p).contains(&Rule::VerificationPending));
        if let Some(Data::Verification(v)) = p.item_mut("VER-001").map(|i| &mut i.data) {
            v.outcome = Outcome::Fail;
        }
        if let Some(Data::Risk(r)) = p.item_mut("RSK-001").map(|i| &mut i.data) {
            r.rating = nexo_core::Rating::new(9, 5, 5);
        }
        let r = rules(&p);
        assert!(r.contains(&Rule::VerificationFailed));
        assert!(r.contains(&Rule::RiskUnmitigated));
        if let Some(Data::Risk(x)) = p.item_mut("RSK-001").map(|i| &mut i.data) {
            x.action = "add a guard".into();
            x.residual = Some(nexo_core::Rating::new(9, 4, 4));
        }
        let r = rules(&p);
        assert!(!r.contains(&Rule::RiskUnmitigated));
        assert!(r.contains(&Rule::RiskStillHigh));
    }

    #[test]
    fn a_released_item_missing_its_content_and_a_duplicate_part_number_are_found() {
        let mut p = Project::new("t");
        p.add_item(Kind::Part, "a").unwrap();
        p.add_item(Kind::Part, "b").unwrap();
        for k in ["PRT-001", "PRT-002"] {
            if let Some(Data::Part(x)) = p.item_mut(k).map(|i| &mut i.data) {
                x.number = "M6-20".into();
                x.revision = "A".into();
            }
        }
        p.item_mut("PRT-001").map(|i| i.state = State::Released);
        p.items.push(nexo_core::Item::new(
            id("PRT-009"),
            "c",
            Data::empty(Kind::Part),
        ));
        p.item_mut("PRT-009").map(|i| i.state = State::Released);
        let r = rules(&p);
        assert!(r.contains(&Rule::DuplicatePartNumber));
        assert!(r.contains(&Rule::ReleasedNoPartNumber));
        assert!(r.contains(&Rule::ReleasedNoRevision));
    }

    #[test]
    fn an_edit_to_a_released_item_is_an_error_until_a_change_approves_it() {
        let mut p = Project::new("t");
        p.add_item(Kind::Requirement, "r").unwrap();
        p.item_mut("REQ-001").map(|i| {
            i.text = "text".into();
            i.state = State::Released;
        });
        p.capture_baseline("v1", "2026-12-09").unwrap();
        p.item_mut("REQ-001").map(|i| i.text = "other".into());
        assert!(rules(&p).contains(&Rule::UncontrolledChange));
        let ch = p.add_change("c", "why", &[id("REQ-001")]).unwrap();
        p.set_change_state(ch.as_str(), nexo_core::ChangeState::Approved)
            .unwrap();
        let r = rules(&p);
        assert!(!r.contains(&Rule::UncontrolledChange));
        assert!(r.contains(&Rule::ChangeOpen));
    }
}
