// SPDX-License-Identifier: MIT OR Apache-2.0
//! Evidence: results brought in from the other Nodalia apps, judged against the measurable
//! targets of the requirements they verify.
//!
//! Nexo never recomputes a result and never converts units. A number is judged only when the
//! quantity and the unit are exactly the ones the target names; anything else is reported as a
//! mismatch for a person to resolve.

use std::path::Path;

use nexo_core::{Cmp, Evidence, Kind, LinkKind, Project, Target};
use nodalia_trace::{Severity, Trace};
use serde::Serialize;

use crate::artifacts::{hash_file, resolve};

/// What one piece of evidence says about one target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Judgement {
    /// The value is on the right side of the limit.
    Meets,
    /// The value is on the wrong side of the limit.
    Violates,
    /// The evidence is about another quantity than the target.
    OtherQuantity,
    /// The evidence is in other units than the target. Nothing is converted.
    OtherUnit,
}

impl Judgement {
    pub fn label(&self) -> &'static str {
        match self {
            Judgement::Meets => "meets the target",
            Judgement::Violates => "violates the target",
            Judgement::OtherQuantity => "is about another quantity than the target",
            Judgement::OtherUnit => "is in other units than the target",
        }
    }
}

/// Judge `evidence` against `target`.
pub fn judge(target: &Target, evidence: &Evidence) -> Judgement {
    if target.quantity.trim() != evidence.quantity.trim() {
        return Judgement::OtherQuantity;
    }
    if target.unit.trim() != evidence.unit.trim() {
        return Judgement::OtherUnit;
    }
    let ok = match target.cmp {
        Cmp::AtMost => evidence.value <= target.limit,
        Cmp::AtLeast => evidence.value >= target.limit,
    };
    if ok {
        Judgement::Meets
    } else {
        Judgement::Violates
    }
}

/// Why a trace could not become evidence.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum IngestError {
    #[error("the trace is not valid: {0}")]
    Trace(String),
    #[error("the trace has no output named `{0}`")]
    NoOutput(String),
}

/// Take the output `symbol` from a calculation trace (the last step that produced it) as
/// evidence. The step's provenance travels with it. Whatever the trace says must be checked
/// before the number is relied on, and every iteration that did not converge, becomes a caveat
/// of the evidence: Nexo records the number and the doubt together.
pub fn from_trace(json: &str, symbol: &str) -> Result<Evidence, IngestError> {
    let trace = Trace::from_json(json).map_err(IngestError::Trace)?;
    let (step, quantity) = trace
        .steps()
        .iter()
        .rev()
        .find_map(|s| {
            s.outputs
                .iter()
                .find(|(name, _)| name == symbol)
                .map(|(_, q)| (s, q))
        })
        .ok_or_else(|| IngestError::NoOutput(symbol.to_owned()))?;
    let mut caveats: Vec<String> = trace.verify.clone();
    caveats.extend(
        trace
            .warnings
            .iter()
            .filter(|w| w.severity == Severity::MustVerify)
            .map(|w| w.message.clone()),
    );
    caveats.extend(
        trace
            .convergence
            .iter()
            .filter(|c| c.step == step.id && !c.converged)
            .map(|c| format!("step {} did not converge ({})", c.step, c.criterion)),
    );
    caveats.dedup();
    let provenance = serde_json::to_value(step.provenance)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    Ok(Evidence {
        provenance,
        tool: format!("{} {}", trace.engine, trace.engine_version),
        quantity: symbol.to_owned(),
        value: quantity.value,
        unit: quantity.unit.clone(),
        caveats,
        ..Evidence::default()
    })
}

/// What the latest evidence of a verification says about one requirement it verifies.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub verification: String,
    pub requirement: String,
    pub judgement: Judgement,
    pub cautioned: bool,
}

/// The verdicts of the latest run of every verification that has one, for each requirement it
/// verifies that sets a target, in project order.
pub fn verdicts(project: &Project) -> Vec<Verdict> {
    let mut out = Vec::new();
    for item in &project.items {
        let Some(v) = item.verification() else {
            continue;
        };
        let Some(latest) = v.runs.last() else {
            continue;
        };
        for link in project.links_from(item.id.as_str()) {
            if link.kind != LinkKind::Verifies {
                continue;
            }
            let Some(target) = project
                .item(link.to.as_str())
                .filter(|r| r.kind() == Kind::Requirement)
                .and_then(|r| r.requirement())
                .and_then(|r| r.target.as_ref())
            else {
                continue;
            };
            out.push(Verdict {
                verification: item.id.to_string(),
                requirement: link.to.to_string(),
                judgement: judge(target, latest),
                cautioned: !latest.caveats.is_empty(),
            });
        }
    }
    out
}

/// Whether the file a run came from still is what it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Unchanged,
    /// The file is not what was recorded: the evidence is stale.
    Changed,
    Missing,
    /// The run recorded no file, so there is nothing to compare.
    NoFile,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RunReport {
    pub verification: String,
    /// Position of the run in the verification, from 0.
    pub run: usize,
    pub file: String,
    pub freshness: Freshness,
    /// Whether this is the verification's latest run, the one its verdict rests on. An older
    /// run whose file was since overwritten is history, not a problem.
    pub latest: bool,
}

/// Compare the file of every run with its recorded checksum. `base` is the folder of the
/// `.nexo` file. Every run is reported; `latest` marks the one that counts.
pub fn check_files(project: &Project, base: &Path) -> Vec<RunReport> {
    let mut out = Vec::new();
    for item in &project.items {
        let Some(v) = item.verification() else {
            continue;
        };
        for (run, e) in v.runs.iter().enumerate() {
            let freshness = match resolve(base, &e.file) {
                None => Freshness::NoFile,
                Some(path) if !path.exists() => Freshness::Missing,
                Some(path) => match hash_file(&path) {
                    Ok(h) if e.hash.trim().eq_ignore_ascii_case(&h) => Freshness::Unchanged,
                    _ => Freshness::Changed,
                },
            };
            out.push(RunReport {
                verification: item.id.to_string(),
                run,
                file: e.file.clone(),
                freshness,
                latest: run + 1 == v.runs.len(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexo_core::{Link, Outcome};
    use nodalia_trace::{Convergence, Provenance, Quantity, Step};

    fn target(cmp: Cmp, limit: f64) -> Target {
        Target {
            quantity: "sigma".into(),
            cmp,
            limit,
            unit: "Pa".into(),
        }
    }

    fn ev(value: f64, unit: &str) -> Evidence {
        Evidence {
            quantity: "sigma".into(),
            value,
            unit: unit.into(),
            ..Evidence::default()
        }
    }

    #[test]
    fn a_limit_is_inclusive_and_the_wrong_side_violates() {
        let t = target(Cmp::AtMost, 100.0);
        assert_eq!(judge(&t, &ev(100.0, "Pa")), Judgement::Meets);
        assert_eq!(judge(&t, &ev(100.0001, "Pa")), Judgement::Violates);
        let t = target(Cmp::AtLeast, 2.0);
        assert_eq!(judge(&t, &ev(1.9, "Pa")), Judgement::Violates);
        assert_eq!(judge(&t, &ev(2.0, "Pa")), Judgement::Meets);
    }

    #[test]
    fn other_units_or_quantities_are_never_converted_or_guessed() {
        let t = target(Cmp::AtMost, 100.0);
        // 0.00001 MPa would be 10 Pa, but Nexo does not convert: it asks.
        assert_eq!(judge(&t, &ev(0.00001, "MPa")), Judgement::OtherUnit);
        let mut other = ev(1.0, "Pa");
        other.quantity = "tau".into();
        assert_eq!(judge(&t, &other), Judgement::OtherQuantity);
    }

    fn trace_json() -> String {
        trace_with(true)
    }

    fn trace_with(with_unconverged: bool) -> String {
        let mut t = Trace::new("abaco", "0.24.0");
        t.record(
            Step::new("s1", Provenance::Analytic, "Bending stress")
                .formula("mechanics.beam.bending_stress")
                .input("M", Quantity::new(500.0, "N*m"))
                .output("sigma", Quantity::new(80.0e6, "Pa")),
        )
        .unwrap();
        if !with_unconverged {
            return t.to_json().unwrap();
        }
        t.record(
            Step::new("s2", Provenance::Numerical, "Fixed point")
                .method("newton-raphson")
                .output("x", Quantity::new(1.5, "")),
        )
        .unwrap();
        t.record_convergence(Convergence {
            step: "s2".into(),
            criterion: "|dx| < 1e-9".into(),
            tolerance: 1e-9,
            achieved: 1e-3,
            iterations: 50,
            converged: false,
            history: vec![],
            history_stride: 1,
        })
        .unwrap();
        t.to_json().unwrap()
    }

    #[test]
    fn a_trace_output_becomes_evidence_with_its_provenance_and_tool() {
        let e = from_trace(&trace_with(false), "sigma").unwrap();
        assert_eq!(e.provenance, "analytic");
        assert_eq!(e.tool, "abaco 0.24.0");
        assert_eq!((e.value, e.unit.as_str()), (80.0e6, "Pa"));
        assert!(e.caveats.is_empty());
    }

    #[test]
    fn what_the_tool_doubts_travels_with_the_number() {
        let e = from_trace(&trace_json(), "x").unwrap();
        assert_eq!(e.provenance, "numerical");
        assert_eq!(e.caveats.len(), 2, "{:?}", e.caveats);
        assert!(e.caveats.iter().any(|c| c.contains("did not converge")));
        // A warning that the trace raises for the whole calculation cannot be told apart per
        // output, so an output of the same trace carries it too: the doubt is never dropped.
        assert!(!from_trace(&trace_json(), "sigma")
            .unwrap()
            .caveats
            .is_empty());
    }

    #[test]
    fn a_missing_symbol_or_a_bad_trace_is_an_error() {
        assert_eq!(
            from_trace(&trace_json(), "nope"),
            Err(IngestError::NoOutput("nope".into()))
        );
        assert!(matches!(
            from_trace("{", "sigma"),
            Err(IngestError::Trace(_))
        ));
    }

    #[test]
    fn the_latest_run_is_the_one_judged_against_each_target_it_verifies() {
        let mut p = Project::new("t");
        let r = p.add_item(Kind::Requirement, "Stress").unwrap();
        let v = p.add_item(Kind::Verification, "Beam stress").unwrap();
        p.add_link(Link::new(v.clone(), r.clone(), LinkKind::Verifies))
            .unwrap();
        assert!(verdicts(&p).is_empty());
        p.set_target(r.as_str(), Some(target(Cmp::AtMost, 100.0e6)))
            .unwrap();
        p.add_evidence(v.as_str(), ev(120.0e6, "Pa")).unwrap();
        assert_eq!(verdicts(&p)[0].judgement, Judgement::Violates);
        p.add_evidence(v.as_str(), ev(80.0e6, "Pa")).unwrap();
        let verdicts = verdicts(&p);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].judgement, Judgement::Meets);
        assert!(!verdicts[0].cautioned);
        let _ = Outcome::Pass;
    }

    #[test]
    fn the_checks_report_violations_cautions_and_a_pass_with_nothing_behind_it() {
        use crate::check::check;
        use crate::finding::Rule;
        let mut p = Project::new("t");
        let r = p.add_item(Kind::Requirement, "Stress").unwrap();
        let v = p.add_item(Kind::Verification, "Beam").unwrap();
        p.add_link(Link::new(v.clone(), r.clone(), LinkKind::Verifies))
            .unwrap();
        p.set_target(r.as_str(), Some(target(Cmp::AtMost, 100.0)))
            .unwrap();
        if let Some(nexo_core::Data::Verification(x)) = p.item_mut(v.as_str()).map(|i| &mut i.data)
        {
            x.outcome = Outcome::Pass;
        }
        let rules = |p: &Project| check(p).iter().map(|f| f.rule).collect::<Vec<_>>();
        assert!(rules(&p).contains(&Rule::PassWithoutEvidence));
        let mut e = ev(500.0, "Pa");
        e.caveats = vec!["verify the mesh".into()];
        p.add_evidence(v.as_str(), e).unwrap();
        let r = rules(&p);
        assert!(!r.contains(&Rule::PassWithoutEvidence));
        assert!(r.contains(&Rule::EvidenceViolatesTarget));
        assert!(r.contains(&Rule::EvidenceCautioned));
        p.add_evidence(v.as_str(), ev(5.0, "kPa")).unwrap();
        assert!(rules(&p).contains(&Rule::EvidenceNotComparable));
    }

    #[test]
    fn a_changed_or_missing_result_file_makes_the_evidence_stale() {
        let dir = std::env::temp_dir().join(format!("nexo-ev-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("trace.json");
        std::fs::write(&file, "one").unwrap();
        let mut p = Project::new("t");
        let v = p.add_item(Kind::Verification, "v").unwrap();
        let mut e = ev(1.0, "Pa");
        e.file = "trace.json".into();
        e.hash = hash_file(&file).unwrap();
        p.add_evidence(v.as_str(), e.clone()).unwrap();
        e.file = "gone.json".into();
        p.add_evidence(v.as_str(), e.clone()).unwrap();
        e.file = String::new();
        p.add_evidence(v.as_str(), e).unwrap();
        let fresh = |p: &Project| {
            check_files(p, &dir)
                .iter()
                .map(|r| r.freshness)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            fresh(&p),
            [Freshness::Unchanged, Freshness::Missing, Freshness::NoFile]
        );
        std::fs::write(&file, "two").unwrap();
        assert_eq!(fresh(&p)[0], Freshness::Changed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn evidence_that_is_not_a_number_is_refused() {
        let mut p = Project::new("t");
        let v = p.add_item(Kind::Verification, "v").unwrap();
        assert!(p.add_evidence(v.as_str(), ev(f64::NAN, "Pa")).is_err());
        assert!(p.add_evidence("NOPE-1", ev(1.0, "Pa")).is_err());
        let r = p.add_item(Kind::Requirement, "r").unwrap();
        assert!(p.add_evidence(r.as_str(), ev(1.0, "Pa")).is_err());
    }
}
