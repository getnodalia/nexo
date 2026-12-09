// SPDX-License-Identifier: MIT OR Apache-2.0
//! CSV for spreadsheets: the verification matrix, the bill of materials, the FMEA table and the
//! findings. Text cells that a spreadsheet could take for a formula are defused.

use crate::bom::Bom;
use crate::coverage::Coverage;
use crate::finding::Finding;
use crate::fmea;

/// One CSV cell for `text`: quoted when it needs it, and prefixed with `'` when it starts with
/// a character a spreadsheet reads as the start of a formula (`=`, `+`, `-`, `@`, tab, return),
/// so opening an exported file never runs anything.
pub fn cell(text: &str) -> String {
    let mut s = text.to_owned();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains([',', '"', '\n', '\r']) || s.starts_with('\'') && s.contains(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn row(cells: &[String]) -> String {
    let mut line = cells.join(",");
    line.push_str("\r\n");
    line
}

fn number(n: f64) -> String {
    if n.is_finite() {
        format!("{n}")
    } else {
        String::new()
    }
}

fn optional(n: Option<f64>) -> String {
    n.map(number).unwrap_or_default()
}

/// The verification matrix: one row per requirement.
pub fn matrix_csv(cov: &Coverage) -> String {
    let mut out = row(&[
        "Requirement",
        "Title",
        "Method",
        "Satisfied by",
        "Derived requirements",
        "Verified by",
        "Status",
    ]
    .map(String::from));
    for r in &cov.rows {
        out.push_str(&row(&[
            cell(&r.id),
            cell(&r.title),
            cell(r.method.label()),
            cell(&r.satisfied_by.join(" ")),
            cell(&r.children.join(" ")),
            cell(&r.verified_by.join(" ")),
            cell(r.status.label()),
        ]));
    }
    out
}

pub fn bom_csv(bom: &Bom) -> String {
    let mut out = row(&[
        "Level",
        "Item",
        "Title",
        "Part number",
        "Revision",
        "Per parent",
        "Total",
        "Mass (kg)",
        "Unit cost",
    ]
    .map(String::from));
    for l in &bom.lines {
        out.push_str(&row(&[
            l.depth.to_string(),
            cell(&l.id),
            cell(&l.title),
            cell(&l.number),
            cell(&l.revision),
            number(l.per_parent),
            number(l.total),
            optional(l.mass_kg),
            optional(l.unit_cost),
        ]));
    }
    out
}

pub fn fmea_csv(rows: &[fmea::Row]) -> String {
    let mut out = row(&[
        "Risk",
        "Function",
        "Failure mode",
        "Effect",
        "Cause",
        "S",
        "O",
        "D",
        "RPN",
        "Action",
        "Residual RPN",
    ]
    .map(String::from));
    for r in rows {
        out.push_str(&row(&[
            cell(&r.id),
            cell(&r.function),
            cell(&r.failure_mode),
            cell(&r.effect),
            cell(&r.cause),
            r.rating.severity.to_string(),
            r.rating.occurrence.to_string(),
            r.rating.detection.to_string(),
            r.rpn.to_string(),
            cell(&r.action),
            r.residual_rpn.map(|n| n.to_string()).unwrap_or_default(),
        ]));
    }
    out
}

pub fn findings_csv(findings: &[Finding]) -> String {
    let mut out = row(&["Severity", "Rule", "Message"].map(String::from));
    for f in findings {
        out.push_str(&row(&[
            cell(f.severity.label()),
            cell(f.rule.key()),
            cell(&f.text()),
        ]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_defused_and_quotes_doubled() {
        assert_eq!(cell("plain"), "plain");
        assert_eq!(cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(cell("-1+1"), "'-1+1");
        assert_eq!(cell("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(cell("a,b"), "\"a,b\"");
        assert_eq!(cell("line\nbreak"), "\"line\nbreak\"");
        assert_eq!(cell("\tTab"), "'\tTab");
    }

    #[test]
    fn a_hostile_title_stays_one_cell() {
        let mut p = nexo_core::Project::new("t");
        let id = p
            .add_item(nexo_core::Kind::Requirement, "=cmd|' /C calc'!A0,x")
            .unwrap();
        let csv = matrix_csv(&crate::coverage::coverage(&p));
        let line = csv.lines().nth(1).unwrap();
        assert!(line.starts_with(id.as_str()));
        assert!(line.contains("\"'=cmd|' /C calc'!A0,x\""), "{line}");
    }

    #[test]
    fn non_finite_numbers_leave_the_cell_empty() {
        assert_eq!(number(f64::NAN), "");
        assert_eq!(number(f64::INFINITY), "");
        assert_eq!(number(2.5), "2.5");
        assert_eq!(optional(None), "");
    }
}
