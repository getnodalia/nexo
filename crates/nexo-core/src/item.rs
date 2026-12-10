// SPDX-License-Identifier: MIT OR Apache-2.0
//! The things a project is made of.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::id::Id;
use crate::lifecycle::State;
use crate::limits::{clamp, MAX_TAG, MAX_TAGS, MAX_TEXT, MAX_TITLE};

/// What kind of thing an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Requirement,
    Part,
    Verification,
    Risk,
    Artifact,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Requirement,
        Kind::Part,
        Kind::Verification,
        Kind::Risk,
        Kind::Artifact,
    ];

    /// The prefix of the identifiers given to new items of this kind.
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Requirement => "REQ",
            Kind::Part => "PRT",
            Kind::Verification => "VER",
            Kind::Risk => "RSK",
            Kind::Artifact => "ART",
        }
    }

    /// The English name, which the interface translates.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Requirement => "Requirement",
            Kind::Part => "Part",
            Kind::Verification => "Verification",
            Kind::Risk => "Risk",
            Kind::Artifact => "Artifact",
        }
    }

    /// The name used in files and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Requirement => "requirement",
            Kind::Part => "part",
            Kind::Verification => "verification",
            Kind::Risk => "risk",
            Kind::Artifact => "artifact",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.key() == key)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// How a requirement is shown to be met.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Test,
    Analysis,
    Inspection,
    Demonstration,
}

impl Method {
    pub const ALL: [Method; 4] = [
        Method::Test,
        Method::Analysis,
        Method::Inspection,
        Method::Demonstration,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Method::Test => "Test",
            Method::Analysis => "Analysis",
            Method::Inspection => "Inspection",
            Method::Demonstration => "Demonstration",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Method::Test => "test",
            Method::Analysis => "analysis",
            Method::Inspection => "inspection",
            Method::Demonstration => "demonstration",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    #[default]
    Functional,
    Performance,
    Interface,
    Safety,
    Regulatory,
    Constraint,
}

impl Class {
    pub const ALL: [Class; 6] = [
        Class::Functional,
        Class::Performance,
        Class::Interface,
        Class::Safety,
        Class::Regulatory,
        Class::Constraint,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Class::Functional => "Functional",
            Class::Performance => "Performance",
            Class::Interface => "Interface",
            Class::Safety => "Safety",
            Class::Regulatory => "Regulatory",
            Class::Constraint => "Constraint",
        }
    }
}

/// MoSCoW priority.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Must,
    #[default]
    Should,
    Could,
    Wont,
}

impl Priority {
    pub const ALL: [Priority; 4] = [
        Priority::Must,
        Priority::Should,
        Priority::Could,
        Priority::Wont,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Priority::Must => "Must",
            Priority::Should => "Should",
            Priority::Could => "Could",
            Priority::Wont => "Won't",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Requirement {
    pub class: Class,
    pub priority: Priority,
    /// How it is meant to be verified.
    pub method: Method,
    pub rationale: String,
    /// The measurable limit the requirement sets, when it sets one, so evidence can be judged
    /// against it instead of being read by eye.
    pub target: Option<Target>,
}

/// Which side of a limit a value must stay on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cmp {
    AtMost,
    AtLeast,
}

impl Cmp {
    pub fn key(self) -> &'static str {
        match self {
            Cmp::AtMost => "at_most",
            Cmp::AtLeast => "at_least",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Cmp::AtMost => "at most",
            Cmp::AtLeast => "at least",
        }
    }
}

/// A quantity with a limit and its unit. Units are compared as written, never converted: a
/// result in other units is reported as a mismatch rather than reinterpreted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// The name the evidence calls the quantity by (`sigma_max`).
    pub quantity: String,
    pub cmp: Cmp,
    pub limit: f64,
    /// Unit expression, empty for a dimensionless quantity.
    pub unit: String,
}

/// One result brought into the project as evidence: what was computed or measured, by which
/// tool, from which file (with its checksum, so a later change to the file is noticed).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Evidence {
    /// When it was recorded, as the caller wrote it.
    pub at: String,
    pub app: App,
    /// The tool and its version, as the result's own record names them (`abaco 0.24.0`).
    pub tool: String,
    /// How the number was obtained: `analytic`, `numerical`, `empirical`, `experimental`.
    pub provenance: String,
    /// The file the result came from, relative to the `.nexo` file or absolute.
    pub file: String,
    /// The file's checksum when it was recorded.
    pub hash: String,
    pub quantity: String,
    pub value: f64,
    pub unit: String,
    /// What the tool itself said must be checked before the number is relied on.
    pub caveats: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sourcing {
    #[default]
    Make,
    Buy,
    Reuse,
}

impl Sourcing {
    pub const ALL: [Sourcing; 3] = [Sourcing::Make, Sourcing::Buy, Sourcing::Reuse];
    pub fn label(self) -> &'static str {
        match self {
            Sourcing::Make => "Make",
            Sourcing::Buy => "Buy",
            Sourcing::Reuse => "Reuse",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    /// The part number, as the supplier or the drawing writes it.
    pub number: String,
    pub revision: String,
    pub sourcing: Sourcing,
    /// Mass of one, in kilograms, when known.
    pub mass_kg: Option<f64>,
    /// Cost of one, in the project's currency, when known.
    pub unit_cost: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    #[default]
    Pending,
    Pass,
    Fail,
    Waived,
}

impl Outcome {
    pub const ALL: [Outcome; 4] = [
        Outcome::Pending,
        Outcome::Pass,
        Outcome::Fail,
        Outcome::Waived,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Pending => "Pending",
            Outcome::Pass => "Pass",
            Outcome::Fail => "Fail",
            Outcome::Waived => "Waived",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Verification {
    pub method: Method,
    pub outcome: Outcome,
    /// Where the result is: a report, a log, a file.
    pub evidence: String,
    /// Results brought in from other tools, oldest first.
    pub runs: Vec<Evidence>,
}

/// Severity, occurrence and detection, each from 1 (best) to 10 (worst).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    pub severity: u8,
    pub occurrence: u8,
    pub detection: u8,
}

impl Rating {
    pub const fn new(severity: u8, occurrence: u8, detection: u8) -> Rating {
        Rating {
            severity,
            occurrence,
            detection,
        }
    }

    /// Whether each number is from 1 to 10.
    pub fn is_valid(&self) -> bool {
        [self.severity, self.occurrence, self.detection]
            .iter()
            .all(|n| (1..=10).contains(n))
    }

    /// The risk priority number: severity × occurrence × detection, from 1 to 1000.
    pub fn rpn(&self) -> u32 {
        u32::from(self.severity) * u32::from(self.occurrence) * u32::from(self.detection)
    }
}

impl Default for Rating {
    fn default() -> Self {
        Rating::new(1, 1, 1)
    }
}

/// A failure mode and its effects (FMEA).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Risk {
    /// The function or step that can fail.
    pub function: String,
    pub failure_mode: String,
    pub effect: String,
    pub cause: String,
    pub rating: Rating,
    /// What is done about it.
    pub action: String,
    /// The rating expected once the action is in place.
    pub residual: Option<Rating>,
}

/// The other Nodalia apps whose files a project can point at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum App {
    Forja,
    Torno,
    Vortia,
    Circuito,
    Abaco,
    #[default]
    Other,
}

impl App {
    pub const ALL: [App; 6] = [
        App::Forja,
        App::Torno,
        App::Vortia,
        App::Circuito,
        App::Abaco,
        App::Other,
    ];
    pub fn label(self) -> &'static str {
        match self {
            App::Forja => "Forja",
            App::Torno => "Torno",
            App::Vortia => "Vortia",
            App::Circuito => "Circuito",
            App::Abaco => "Ábaco",
            App::Other => "Other",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            App::Forja => "forja",
            App::Torno => "torno",
            App::Vortia => "vortia",
            App::Circuito => "circuito",
            App::Abaco => "abaco",
            App::Other => "other",
        }
    }
}

/// A file made in another app (a drawing, a model, a study, a schematic, a notebook), by path
/// and revision. Nexo records it; it never opens or changes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artifact {
    pub app: App,
    /// Relative to the `.nexo` file, or absolute.
    pub path: String,
    pub revision: String,
    /// A checksum of the file when it was linked, so a change in it is noticed.
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Data {
    Requirement(Requirement),
    Part(Part),
    Verification(Verification),
    Risk(Risk),
    Artifact(Artifact),
}

impl Data {
    pub fn kind(&self) -> Kind {
        match self {
            Data::Requirement(_) => Kind::Requirement,
            Data::Part(_) => Kind::Part,
            Data::Verification(_) => Kind::Verification,
            Data::Risk(_) => Kind::Risk,
            Data::Artifact(_) => Kind::Artifact,
        }
    }

    /// An empty payload of `kind`.
    pub fn empty(kind: Kind) -> Data {
        match kind {
            Kind::Requirement => Data::Requirement(Requirement::default()),
            Kind::Part => Data::Part(Part::default()),
            Kind::Verification => Data::Verification(Verification::default()),
            Kind::Risk => Data::Risk(Risk::default()),
            Kind::Artifact => Data::Artifact(Artifact::default()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub state: State,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub data: Data,
}

impl Item {
    pub fn new(id: Id, title: impl Into<String>, data: Data) -> Item {
        Item {
            id,
            title: title.into(),
            text: String::new(),
            state: State::Draft,
            owner: String::new(),
            tags: Vec::new(),
            data,
        }
    }

    pub fn kind(&self) -> Kind {
        self.data.kind()
    }

    /// Cut every text to its limit, drop empty tags and keep at most [`MAX_TAGS`]. What the
    /// window calls after a person typed, and what a file's contents go through on reading.
    pub fn clamp(&mut self) {
        clamp(&mut self.title, MAX_TITLE);
        clamp(&mut self.text, MAX_TEXT);
        clamp(&mut self.owner, MAX_TITLE);
        self.tags.retain(|t| !t.trim().is_empty());
        self.tags.truncate(MAX_TAGS);
        for tag in &mut self.tags {
            clamp(tag, MAX_TAG);
        }
        match &mut self.data {
            Data::Requirement(r) => {
                clamp(&mut r.rationale, MAX_TEXT);
                r.target = r
                    .target
                    .take()
                    .filter(|t| t.limit.is_finite())
                    .map(|mut t| {
                        clamp(&mut t.quantity, MAX_TITLE);
                        clamp(&mut t.unit, MAX_TITLE);
                        t
                    });
            }
            Data::Part(p) => {
                clamp(&mut p.number, MAX_TITLE);
                clamp(&mut p.revision, MAX_TITLE);
                p.mass_kg = p.mass_kg.filter(|m| m.is_finite() && *m >= 0.0);
                p.unit_cost = p.unit_cost.filter(|m| m.is_finite() && *m >= 0.0);
            }
            Data::Verification(v) => {
                clamp(&mut v.evidence, MAX_TEXT);
                v.runs.retain(|e| e.value.is_finite());
                v.runs.truncate(crate::limits::MAX_RUNS);
                for e in &mut v.runs {
                    for text in [
                        &mut e.at,
                        &mut e.tool,
                        &mut e.provenance,
                        &mut e.hash,
                        &mut e.quantity,
                        &mut e.unit,
                    ] {
                        clamp(text, MAX_TITLE);
                    }
                    clamp(&mut e.file, MAX_TEXT);
                    e.caveats.truncate(crate::limits::MAX_CAVEATS);
                    for c in &mut e.caveats {
                        clamp(c, MAX_TEXT);
                    }
                }
            }
            Data::Risk(r) => {
                for text in [
                    &mut r.function,
                    &mut r.failure_mode,
                    &mut r.effect,
                    &mut r.cause,
                    &mut r.action,
                ] {
                    clamp(text, MAX_TEXT);
                }
            }
            Data::Artifact(a) => {
                clamp(&mut a.path, MAX_TEXT);
                clamp(&mut a.revision, MAX_TITLE);
                clamp(&mut a.hash, MAX_TITLE);
            }
        }
    }

    pub fn requirement(&self) -> Option<&Requirement> {
        match &self.data {
            Data::Requirement(r) => Some(r),
            _ => None,
        }
    }

    pub fn part(&self) -> Option<&Part> {
        match &self.data {
            Data::Part(p) => Some(p),
            _ => None,
        }
    }

    pub fn verification(&self) -> Option<&Verification> {
        match &self.data {
            Data::Verification(v) => Some(v),
            _ => None,
        }
    }

    pub fn risk(&self) -> Option<&Risk> {
        match &self.data {
            Data::Risk(r) => Some(r),
            _ => None,
        }
    }

    pub fn artifact(&self) -> Option<&Artifact> {
        match &self.data {
            Data::Artifact(a) => Some(a),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn requirement() -> Item {
        let id = Id::parse("REQ-001").unwrap();
        Item::new(id, "Mass", Data::Requirement(Requirement::default()))
    }

    #[test]
    fn an_item_round_trips_with_its_kind_flattened() {
        let item = requirement();
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"kind\":\"requirement\""), "{json}");
        assert!(json.contains("\"class\":\"functional\""), "{json}");
        let back: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item);
    }

    #[test]
    fn a_minimal_item_reads_with_defaults() {
        let item: Item =
            serde_json::from_str(r#"{"id":"PRT-1","title":"Frame","kind":"part"}"#).unwrap();
        assert_eq!(item.kind(), Kind::Part);
        assert_eq!(item.state, State::Draft);
        assert_eq!(item.part().map(|p| p.mass_kg), Some(None));
    }

    #[test]
    fn an_unknown_kind_is_an_error_not_a_panic() {
        assert!(
            serde_json::from_str::<Item>(r#"{"id":"X-1","title":"t","kind":"widget"}"#).is_err()
        );
        assert!(serde_json::from_str::<Item>(r#"{"id":"X-1","title":"t"}"#).is_err());
    }

    #[test]
    fn rpn_is_the_product_and_validity_is_one_to_ten() {
        assert_eq!(Rating::new(9, 4, 5).rpn(), 180);
        assert_eq!(Rating::new(10, 10, 10).rpn(), 1000);
        assert!(Rating::new(1, 10, 5).is_valid());
        assert!(!Rating::new(0, 5, 5).is_valid());
        assert!(!Rating::new(5, 11, 5).is_valid());
    }

    #[test]
    fn clamp_cuts_on_character_boundaries_and_drops_bad_numbers() {
        let mut item = requirement();
        item.title = "ñ".repeat(MAX_TITLE + 10);
        item.tags = vec![String::new(), "  ".into(), "ok".into()];
        item.clamp();
        assert_eq!(item.title.chars().count(), MAX_TITLE);
        assert_eq!(item.tags, vec!["ok".to_owned()]);

        let mut part = Item::new(
            Id::parse("PRT-1").unwrap(),
            "p",
            Data::Part(Part {
                mass_kg: Some(f64::NAN),
                unit_cost: Some(-3.0),
                ..Part::default()
            }),
        );
        part.clamp();
        assert_eq!(part.part().and_then(|p| p.mass_kg), None);
        assert_eq!(part.part().and_then(|p| p.unit_cost), None);
    }

    #[test]
    fn every_kind_has_a_distinct_prefix_and_key() {
        let mut prefixes: Vec<_> = Kind::ALL.iter().map(|k| k.prefix()).collect();
        prefixes.sort();
        prefixes.dedup();
        assert_eq!(prefixes.len(), Kind::ALL.len());
        for k in Kind::ALL {
            assert_eq!(Kind::from_key(k.key()), Some(k));
            assert_eq!(Data::empty(k).kind(), k);
        }
    }
}
