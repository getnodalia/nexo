// SPDX-License-Identifier: MIT OR Apache-2.0
//! A small worked project to open on first run, so every view has something to show: an
//! electric kick scooter, with requirements, an assembly, verifications, risks and files from
//! the other apps. It is mostly in order and keeps a few honest gaps, so the checks have
//! something to say. Every file path in it is made up: the files do not exist.

use nexo_core::{
    App, Class, Data, Id, Link, LinkKind, Method, Outcome, Priority, Project, Rating, Sourcing,
    State,
};

fn id(s: &str) -> Id {
    // Every literal below is a valid identifier; the fallback only keeps this total.
    Id::parse(s).unwrap_or_else(|_| fallback())
}

#[allow(clippy::expect_used)]
fn fallback() -> Id {
    Id::parse("X").expect("`X` is a valid identifier")
}

struct B(Project);

impl B {
    fn put(&mut self, key: &str, title: &str, text: &str, state: State, data: Data) {
        let mut item = nexo_core::Item::new(id(key), title, data);
        item.text = text.to_owned();
        item.state = state;
        item.owner = "Team".to_owned();
        let _ = self.0.insert_item(item);
    }

    fn link(&mut self, from: &str, to: &str, kind: LinkKind, quantity: Option<f64>) {
        let mut l = Link::new(id(from), id(to), kind);
        l.quantity = quantity;
        let _ = self.0.add_link(l);
    }
}

fn requirement(class: Class, priority: Priority, method: Method, rationale: &str) -> Data {
    Data::Requirement(nexo_core::Requirement {
        class,
        priority,
        method,
        rationale: rationale.to_owned(),
        target: None,
    })
}

#[allow(clippy::too_many_arguments)]
fn part(number: &str, rev: &str, sourcing: Sourcing, mass: Option<f64>, cost: Option<f64>) -> Data {
    Data::Part(nexo_core::Part {
        number: number.to_owned(),
        revision: rev.to_owned(),
        sourcing,
        mass_kg: mass,
        unit_cost: cost,
    })
}

fn verification(method: Method, outcome: Outcome, evidence: &str) -> Data {
    Data::Verification(nexo_core::Verification {
        method,
        outcome,
        evidence: evidence.to_owned(),
        runs: Vec::new(),
    })
}

fn artifact(app: App, path: &str, revision: &str) -> Data {
    Data::Artifact(nexo_core::Artifact {
        app,
        path: path.to_owned(),
        revision: revision.to_owned(),
        hash: String::new(),
    })
}

/// The sample project, in English; the interface translates what it shows around it.
pub fn sample() -> Project {
    use Class::*;
    use Method as M;
    use State::*;
    let mut p = Project::new("Electric kick scooter");
    p.description = "A worked example: a folding electric scooter for city commuting.".to_owned();
    let mut b = B(std::mem::replace(&mut p, Project::new("")));

    b.put(
        "REQ-001",
        "Range",
        "The scooter shall travel at least 25 km on one charge at 20 km/h on flat ground.",
        Released,
        requirement(
            Performance,
            Priority::Must,
            M::Test,
            "Commuters ride 10 km each way.",
        ),
    );
    b.put(
        "REQ-002",
        "Battery capacity",
        "The battery shall store at least 360 Wh.",
        Released,
        requirement(
            Performance,
            Priority::Must,
            M::Analysis,
            "Derived from the range and the motor's consumption.",
        ),
    );
    b.put(
        "REQ-003",
        "Mass",
        "The scooter shall weigh no more than 16 kg.",
        Released,
        requirement(
            Constraint,
            Priority::Must,
            M::Inspection,
            "It is carried up stairs.",
        ),
    );
    b.put(
        "REQ-004",
        "Folded length",
        "The folded scooter shall be shorter than 55 cm.",
        InReview,
        requirement(
            Interface,
            Priority::Should,
            M::Inspection,
            "It has to fit under a train seat.",
        ),
    );
    b.put(
        "REQ-005",
        "Braking distance",
        "The scooter shall stop within 4 m from 20 km/h on a dry road.",
        Released,
        requirement(Safety, Priority::Must, M::Test, "Traffic safety."),
    );
    b.put(
        "REQ-006",
        "Water protection",
        "The electronics shall withstand splashes from any direction.",
        Draft,
        requirement(Regulatory, Priority::Should, M::Test, "Riding in the rain."),
    );
    b.put(
        "REQ-007",
        "Companion app",
        "The scooter shall show its charge on a phone.",
        Draft,
        requirement(
            Functional,
            Priority::Wont,
            M::Demonstration,
            "Postponed to the second version.",
        ),
    );
    b.link("REQ-002", "REQ-001", LinkKind::DerivesFrom, None);

    b.put(
        "PRT-001",
        "Scooter",
        "",
        Released,
        part("SC-100", "B", Sourcing::Make, Some(5.2), Some(48.0)),
    );
    b.put(
        "PRT-002",
        "Frame and fold joint",
        "",
        Released,
        part("SC-110", "B", Sourcing::Make, Some(3.9), Some(62.0)),
    );
    b.put(
        "PRT-003",
        "Battery pack 36 V 10 Ah",
        "",
        Released,
        part("BT-360", "A", Sourcing::Buy, Some(2.4), Some(140.0)),
    );
    b.put(
        "PRT-004",
        "Hub motor 350 W",
        "",
        Released,
        part("MT-350", "A", Sourcing::Buy, Some(3.1), Some(95.0)),
    );
    b.put(
        "PRT-005",
        "Controller",
        "",
        InReview,
        part("EC-036", "C", Sourcing::Make, Some(0.25), Some(24.0)),
    );
    b.put(
        "PRT-006",
        "Disc brake set",
        "",
        Released,
        part("BR-160", "A", Sourcing::Buy, Some(0.6), Some(31.0)),
    );
    b.put(
        "PRT-007",
        "M6 × 20 bolt",
        "",
        Released,
        part("M6-20", "A", Sourcing::Buy, Some(0.012), Some(0.15)),
    );
    b.put(
        "PRT-008",
        "Deck",
        "",
        Draft,
        part("SC-120", "A", Sourcing::Make, None, None),
    );
    for (child, qty) in [
        ("PRT-002", 1.0),
        ("PRT-003", 1.0),
        ("PRT-004", 1.0),
        ("PRT-005", 1.0),
        ("PRT-006", 1.0),
        ("PRT-008", 1.0),
        ("PRT-007", 8.0),
    ] {
        b.link("PRT-001", child, LinkKind::Contains, Some(qty));
    }
    b.link("PRT-001", "REQ-003", LinkKind::Satisfies, None);
    b.link("PRT-003", "REQ-002", LinkKind::Satisfies, None);
    b.link("PRT-004", "REQ-001", LinkKind::Satisfies, None);
    b.link("PRT-006", "REQ-005", LinkKind::Satisfies, None);
    b.link("PRT-002", "REQ-004", LinkKind::Satisfies, None);

    b.put(
        "VER-001",
        "Range test on the track",
        "",
        Released,
        verification(M::Test, Outcome::Pass, "reports/range-2026-11.pdf"),
    );
    b.put(
        "VER-002",
        "Weigh the prototype",
        "",
        Released,
        verification(M::Inspection, Outcome::Pass, "reports/mass.csv"),
    );
    b.put(
        "VER-003",
        "Braking test, dry",
        "",
        InReview,
        verification(M::Test, Outcome::Pending, ""),
    );
    b.put(
        "VER-004",
        "Capacity from the cell datasheet",
        "",
        Released,
        verification(M::Analysis, Outcome::Pass, "analysis/capacity.abaco"),
    );
    b.link("VER-001", "REQ-001", LinkKind::Verifies, None);
    b.link("VER-002", "REQ-003", LinkKind::Verifies, None);
    b.link("VER-003", "REQ-005", LinkKind::Verifies, None);
    b.link("VER-004", "REQ-002", LinkKind::Verifies, None);

    b.put(
        "RSK-001",
        "Battery overheats while charging",
        "",
        Released,
        Data::Risk(nexo_core::Risk {
            function: "Store energy".to_owned(),
            failure_mode: "Cell overheats during charging".to_owned(),
            effect: "Fire".to_owned(),
            cause: "Charger fault or damaged cell".to_owned(),
            rating: Rating::new(10, 3, 4),
            action: "Pack temperature cut-off in the controller; certified charger".to_owned(),
            residual: Some(Rating::new(10, 2, 2)),
        }),
    );
    b.put(
        "RSK-002",
        "Fold joint opens while riding",
        "",
        Draft,
        Data::Risk(nexo_core::Risk {
            function: "Hold the stem".to_owned(),
            failure_mode: "Latch releases under load".to_owned(),
            effect: "Rider falls".to_owned(),
            cause: "Wear in the latch".to_owned(),
            rating: Rating::new(9, 4, 6),
            action: String::new(),
            residual: None,
        }),
    );
    b.put(
        "RSK-003",
        "Brake fades on a long descent",
        "",
        Draft,
        Data::Risk(nexo_core::Risk {
            function: "Stop".to_owned(),
            failure_mode: "Pads overheat".to_owned(),
            effect: "Longer stopping distance".to_owned(),
            cause: "Long descents".to_owned(),
            rating: Rating::new(6, 3, 4),
            action: "Heat test on the track".to_owned(),
            residual: None,
        }),
    );
    b.link("PRT-005", "RSK-001", LinkKind::Mitigates, None);
    b.link("PRT-006", "RSK-003", LinkKind::Mitigates, None);

    b.put(
        "ART-001",
        "Frame drawing",
        "",
        Released,
        artifact(App::Forja, "drawings/frame.dxf", "B"),
    );
    b.put(
        "ART-002",
        "Frame solid model",
        "",
        Released,
        artifact(App::Torno, "models/frame.torno", "B"),
    );
    b.put(
        "ART-003",
        "Controller schematic",
        "",
        InReview,
        artifact(App::Circuito, "electronics/controller.circuito", "C"),
    );
    b.put(
        "ART-004",
        "Range model",
        "",
        Released,
        artifact(App::Abaco, "analysis/capacity.abaco", "A"),
    );
    b.link("PRT-002", "ART-001", LinkKind::References, None);
    b.link("PRT-002", "ART-002", LinkKind::References, None);
    b.link("PRT-005", "ART-003", LinkKind::References, None);
    b.link("VER-004", "ART-004", LinkKind::References, None);

    let mut p = b.0;
    let _ = p.add_change(
        "Bigger battery",
        "Range fell short in the first test",
        &[id("PRT-003"), id("REQ-002")],
    );
    let _ = p.capture_baseline("Design review 1", "2026-11-20");
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check;
    use crate::{Rule, Severity};
    use nexo_core::Kind;

    #[test]
    fn the_sample_is_valid_complete_and_not_perfect() {
        let p = sample();
        assert_eq!(p.items.len(), 7 + 8 + 4 + 3 + 4, "every item was inserted");
        assert!(p.check_limits().is_ok());
        let findings = check(&p);
        assert!(
            !findings.iter().any(|f| f.severity == Severity::Error),
            "the sample has no errors: {findings:?}"
        );
        let rules: Vec<_> = findings.iter().map(|f| f.rule).collect();
        for rule in [
            Rule::RiskUnmitigated,
            Rule::RequirementNotVerified,
            Rule::VerificationPending,
            Rule::ChangeOpen,
        ] {
            assert!(rules.contains(&rule), "{rule:?} in {rules:?}");
        }
    }

    #[test]
    fn the_sample_round_trips_through_json() {
        let p = sample();
        let back = Project::from_json(&p.to_json().unwrap()).unwrap();
        assert_eq!(back, p);
        assert!(p.items.iter().any(|i| i.kind() == Kind::Artifact));
    }

    #[test]
    fn the_assembly_adds_up() {
        let b = crate::bom::bom(&sample(), "PRT-001").unwrap();
        assert_eq!(
            b.flat
                .iter()
                .find(|f| f.id == "PRT-007")
                .map(|f| f.quantity),
            Some(8.0)
        );
        assert_eq!(b.totals.unknown_mass, 1, "the deck has no mass yet");
        assert!(b.warnings.is_empty());
    }
}
