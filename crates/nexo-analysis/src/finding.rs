// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a check reports: a rule that was broken, how serious it is and which items it is about.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The project contradicts itself, or a controlled item was changed without authority.
    Error,
    /// A gap to close before release.
    Warning,
    Info,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "note",
        }
    }
}

macro_rules! rules {
    ($($name:ident, $key:literal, $sev:ident, $text:literal;)*) => {
        /// A rule a check can report. Each has a stable key (for scripts and agents), a severity
        /// and an English message with `{}` where the finding's items go, in order; the
        /// interface translates the message.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Rule { $($name,)* }

        impl Rule {
            pub const ALL: &'static [Rule] = &[$(Rule::$name,)*];

            pub fn key(self) -> &'static str {
                match self { $(Rule::$name => $key,)* }
            }

            pub fn severity(self) -> Severity {
                match self { $(Rule::$name => Severity::$sev,)* }
            }

            /// The message in English.
            pub fn english(self) -> &'static str {
                match self { $(Rule::$name => $text,)* }
            }
        }
    };
}

rules! {
    DuplicateId, "duplicate_id", Error, "The identifier {} is used by more than one item.";
    DuplicateLink, "duplicate_link", Warning, "{} is linked to {} the same way more than once.";
    DanglingLink, "dangling_link", Error, "A link from {} to {} names an item that is not in the project.";
    LinkNotAllowed, "link_not_allowed", Error, "The link from {} to {} joins kinds of item that cannot be linked that way.";
    SelfLink, "self_link", Error, "{} is linked to itself.";
    Cycle, "cycle", Error, "{} depends on itself through a loop of links.";
    BadQuantity, "bad_quantity", Error, "The quantity of {} in {} is not a number above zero.";
    RatingOutOfRange, "rating_out_of_range", Error, "The rating of {} is outside 1 to 10.";
    ChangeNamesMissingItem, "change_names_missing_item", Error, "The change {} names {}, which is not in the project.";
    ReleasedNoTitle, "released_no_title", Error, "{} is released but has no title.";
    ReleasedNoText, "released_no_text", Error, "{} is released but has no text.";
    ReleasedNoPartNumber, "released_no_part_number", Error, "{} is released but has no part number.";
    ReleasedNoRevision, "released_no_revision", Error, "{} is released but has no revision.";
    ReleasedNoFailureMode, "released_no_failure_mode", Error, "{} is released but names no failure mode.";
    ReleasedNoPath, "released_no_path", Error, "{} is released but names no file.";
    DuplicatePartNumber, "duplicate_part_number", Warning, "{} and {} have the same part number and revision.";
    LinksToObsolete, "links_to_obsolete", Warning, "{} is linked to {}, which is obsolete.";
    RequirementNotSatisfied, "requirement_not_satisfied", Warning, "{} is not satisfied by any part or file.";
    RequirementNotVerified, "requirement_not_verified", Warning, "{} has no verification.";
    VerificationPending, "verification_pending", Info, "{} is still waiting for its verification result.";
    VerificationFailed, "verification_failed", Error, "The verification {} failed.";
    EvidenceViolatesTarget, "evidence_violates_target", Error, "The latest evidence of {} violates the target of {}.";
    EvidenceNotComparable, "evidence_not_comparable", Warning, "The latest evidence of {} cannot be compared with the target of {}: it is about another quantity or in other units.";
    EvidenceCautioned, "evidence_cautioned", Warning, "The latest evidence of {} carries cautions from the tool that produced it.";
    PassWithoutEvidence, "pass_without_evidence", Warning, "{} is marked as passed, but {} sets a target and no evidence is recorded.";
    RiskUnmitigated, "risk_unmitigated", Warning, "The risk {} is high and has neither an action nor a mitigation.";
    RiskStillHigh, "risk_still_high", Warning, "The risk {} is still high after its action.";
    ChangeOpen, "change_open", Warning, "The change {} is not implemented yet.";
    UncontrolledChange, "uncontrolled_change", Error, "{} was released in the baseline {} and has changed without an approved change.";
}

/// One thing a check found.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub rule: Rule,
    pub severity: Severity,
    /// What the message's `{}` stand for, in order.
    pub args: Vec<String>,
}

impl Finding {
    pub fn new(rule: Rule, args: &[&str]) -> Finding {
        Finding {
            rule,
            severity: rule.severity(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
        }
    }

    /// The first item the finding is about, which the interface selects when it is clicked.
    pub fn subject(&self) -> Option<&str> {
        self.args.first().map(String::as_str)
    }

    /// The message in English.
    pub fn text(&self) -> String {
        fill(self.rule.english(), &self.args)
    }
}

/// `template` with each `{}` replaced, in order, by `args`.
pub fn fill<S: AsRef<str>>(template: &str, args: &[S]) -> String {
    let mut out = String::new();
    let mut rest = template;
    for arg in args {
        match rest.split_once("{}") {
            Some((before, after)) => {
                out.push_str(before);
                out.push_str(arg.as_ref());
                rest = after;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_every_message_has_the_right_number_of_holes() {
        let mut keys: Vec<_> = Rule::ALL.iter().map(|r| r.key()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), Rule::ALL.len());
        for rule in Rule::ALL {
            let holes = rule.english().matches("{}").count();
            assert!((1..=2).contains(&holes), "{}", rule.key());
        }
    }

    #[test]
    fn a_finding_reads_as_a_sentence() {
        let f = Finding::new(Rule::DanglingLink, &["PRT-001", "REQ-404"]);
        assert_eq!(
            f.text(),
            "A link from PRT-001 to REQ-404 names an item that is not in the project."
        );
        assert_eq!(f.subject(), Some("PRT-001"));
        assert_eq!(fill("{} and {}", &["a"]), "a and {}");
        assert_eq!(fill("no holes", &["x"]), "no holes");
    }
}
