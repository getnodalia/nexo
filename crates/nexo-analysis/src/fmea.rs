// SPDX-License-Identifier: MIT OR Apache-2.0
//! The FMEA table: every risk with its priority number, before and after its action.

use nexo_core::{LinkKind, Project, Rating};
use serde::Serialize;

use crate::index::Index;

/// A risk priority number from which a failure mode needs an action.
pub const HIGH_RPN: u32 = 100;

/// Whether a rating needs attention: a priority number of [`HIGH_RPN`] or more, or a very
/// severe effect (9 or 10) that is not rare (occurrence 3 or more). This is a default threshold
/// of Nexo's, not a standard's; a project's own criteria go in its risk plan.
pub fn is_high(rating: &Rating) -> bool {
    rating.rpn() >= HIGH_RPN || (rating.severity >= 9 && rating.occurrence >= 3)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub function: String,
    pub failure_mode: String,
    pub effect: String,
    pub cause: String,
    pub rating: Rating,
    pub rpn: u32,
    pub action: String,
    pub residual: Option<Rating>,
    pub residual_rpn: Option<u32>,
    /// Live items that mitigate it.
    pub mitigated_by: Vec<String>,
    pub high: bool,
}

/// Every live risk, the highest priority number first (ties by identifier). Ratings outside
/// 1 to 10 are reported as they are; `check` flags them.
pub fn fmea(project: &Project) -> Vec<Row> {
    let index = Index::new(project);
    let mut rows: Vec<Row> = project
        .items
        .iter()
        .filter(|i| index.is_live(i.id.as_str()))
        .filter_map(|item| {
            let r = item.risk()?;
            let mut mitigated_by: Vec<String> = index
                .inbound(item.id.as_str(), LinkKind::Mitigates)
                .map(|l| l.from.as_str())
                .filter(|f| index.is_live(f))
                .map(str::to_owned)
                .collect();
            mitigated_by.sort();
            mitigated_by.dedup();
            Some(Row {
                id: item.id.as_str().to_owned(),
                function: r.function.clone(),
                failure_mode: r.failure_mode.clone(),
                effect: r.effect.clone(),
                cause: r.cause.clone(),
                rating: r.rating,
                rpn: r.rating.rpn(),
                action: r.action.clone(),
                residual: r.residual,
                residual_rpn: r.residual.map(|x| x.rpn()),
                mitigated_by,
                high: is_high(&r.rating),
            })
        })
        .collect();
    rows.sort_by(|a, b| b.rpn.cmp(&a.rpn).then_with(|| a.id.cmp(&b.id)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexo_core::{Data, Kind};

    #[test]
    fn the_table_is_sorted_by_rpn_and_marks_the_high_ones() {
        let mut p = Project::new("t");
        for (s, o, d) in [(2, 2, 2), (9, 4, 5), (10, 3, 1)] {
            let id = p.add_item(Kind::Risk, "r").unwrap();
            if let Some(Data::Risk(r)) = p.item_mut(id.as_str()).map(|i| &mut i.data) {
                r.rating = Rating::new(s, o, d);
            }
        }
        let rows = fmea(&p);
        assert_eq!(
            rows.iter().map(|r| r.rpn).collect::<Vec<_>>(),
            vec![180, 30, 8]
        );
        assert_eq!(rows[0].id, "RSK-002");
        assert!(
            rows[0].high && rows[1].high,
            "severity 10 with occurrence 3 is high"
        );
        assert!(!rows[2].high);
    }

    #[test]
    fn a_rating_out_of_range_does_not_overflow_the_product() {
        let r = Rating::new(255, 255, 255);
        assert_eq!(r.rpn(), 255 * 255 * 255);
        assert!(is_high(&r));
    }
}
