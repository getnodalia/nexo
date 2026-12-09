// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bills of materials: the indented tree under an assembly, the flat list of what it takes, and
//! the mass and cost rolled up from the parts.
//!
//! A part's own `mass_kg` and `unit_cost` are for one of it, *excluding* the parts it contains;
//! the roll-up adds the contained parts times their quantities. A part with no value contributes
//! nothing and is counted in `unknown_mass` / `unknown_cost`, so a total is never presented as
//! complete when it is not.

use std::collections::BTreeMap;

use nexo_core::limits::{MAX_BOM_LINES, MAX_DEPTH};
use nexo_core::{Error, Kind, LinkKind, Project};
use serde::Serialize;

use crate::index::Index;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub depth: usize,
    pub id: String,
    pub title: String,
    pub number: String,
    pub revision: String,
    /// How many of it one parent holds.
    pub per_parent: f64,
    /// How many of it the whole root takes (the product of the quantities down the tree).
    pub total: f64,
    /// Mass of one, including what it contains, when every part under it has a mass.
    pub mass_kg: Option<f64>,
    pub unit_cost: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Totals {
    pub mass_kg: f64,
    pub cost: f64,
    /// Part occurrences (counted with their quantity) that have no mass, or no cost.
    pub unknown_mass: usize,
    pub unknown_cost: usize,
}

/// One line per distinct part with the quantity the whole root takes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Flat {
    pub id: String,
    pub title: String,
    pub number: String,
    pub revision: String,
    pub quantity: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bom {
    pub root: String,
    pub lines: Vec<Line>,
    pub flat: Vec<Flat>,
    pub totals: Totals,
    /// Things that make it incomplete: a loop that was cut, a depth or size limit that was hit.
    pub warnings: Vec<String>,
}

/// The bill of materials of the part `root`. Obsolete parts are left out.
pub fn bom(project: &Project, root: &str) -> Result<Bom, Error> {
    let index = Index::new(project);
    let item = index
        .item(root)
        .ok_or_else(|| Error::NoItem(root.to_owned()))?;
    if item.kind() != Kind::Part {
        return Err(Error::NoItem(format!("{root} is not a part")));
    }
    let mut state = Walk {
        index: &index,
        lines: Vec::new(),
        flat: BTreeMap::new(),
        totals: Totals::default(),
        warnings: Vec::new(),
        path: vec![root.to_owned()],
    };
    let (mass, cost) = state.visit(root, 0, 1.0, 1.0);
    let _ = (mass, cost);
    let flat = state
        .flat
        .into_iter()
        .map(|(id, quantity)| {
            let item = index.item(&id);
            let part = item.and_then(|i| i.part());
            Flat {
                title: item.map(|i| i.title.clone()).unwrap_or_default(),
                number: part.map(|p| p.number.clone()).unwrap_or_default(),
                revision: part.map(|p| p.revision.clone()).unwrap_or_default(),
                id,
                quantity,
            }
        })
        .collect();
    Ok(Bom {
        root: root.to_owned(),
        lines: state.lines,
        flat,
        totals: state.totals,
        warnings: state.warnings,
    })
}

struct Walk<'a> {
    index: &'a Index<'a>,
    lines: Vec<Line>,
    flat: BTreeMap<String, f64>,
    totals: Totals,
    warnings: Vec<String>,
    /// The parts from the root down to the one being visited, to refuse loops.
    path: Vec<String>,
}

impl Walk<'_> {
    /// Add `id` and what it contains. Returns the rolled-up mass and cost of one of it (`None`
    /// when something under it has no value).
    fn visit(
        &mut self,
        id: &str,
        depth: usize,
        per_parent: f64,
        total: f64,
    ) -> (Option<f64>, Option<f64>) {
        let Some(item) = self.index.item(id) else {
            return (None, None);
        };
        let part = item.part().cloned().unwrap_or_default();
        let at = self.lines.len();
        self.lines.push(Line {
            depth,
            id: id.to_owned(),
            title: item.title.clone(),
            number: part.number.clone(),
            revision: part.revision.clone(),
            per_parent,
            total,
            mass_kg: None,
            unit_cost: None,
        });
        *self.flat.entry(id.to_owned()).or_insert(0.0) += total;

        let mut mass = part.mass_kg;
        let mut cost = part.unit_cost;
        // Own contribution to the totals, once per piece the root takes.
        match part.mass_kg {
            Some(m) => self.totals.mass_kg += m * total,
            None => self.totals.unknown_mass += pieces(total),
        }
        match part.unit_cost {
            Some(c) => self.totals.cost += c * total,
            None => self.totals.unknown_cost += pieces(total),
        }

        let children: Vec<(String, f64)> = self
            .index
            .outbound(id, LinkKind::Contains)
            .filter(|l| self.index.is_live(l.to.as_str()))
            .map(|l| (l.to.as_str().to_owned(), l.count()))
            .collect();
        for (child, qty) in children {
            if !(qty.is_finite() && qty > 0.0) {
                self.warn(format!(
                    "{id} holds {child} a number of times that is not above zero"
                ));
                continue;
            }
            if self.path.iter().any(|p| p == &child) {
                self.warn(format!(
                    "{child} contains itself through {id}; the loop was cut"
                ));
                continue;
            }
            if depth + 1 >= MAX_DEPTH || self.lines.len() >= MAX_BOM_LINES {
                self.warn(format!("the tree below {id} is cut at the limit"));
                continue;
            }
            self.path.push(child.clone());
            let (cm, cc) = self.visit(&child, depth + 1, qty, total * qty);
            self.path.pop();
            mass = match (mass, cm) {
                (Some(a), Some(b)) => Some(a + b * qty),
                _ => None,
            };
            cost = match (cost, cc) {
                (Some(a), Some(b)) => Some(a + b * qty),
                _ => None,
            };
        }
        if let Some(line) = self.lines.get_mut(at) {
            line.mass_kg = mass;
            line.unit_cost = cost;
        }
        (mass, cost)
    }

    fn warn(&mut self, text: String) {
        if self.warnings.len() < 100 && !self.warnings.contains(&text) {
            self.warnings.push(text);
        }
    }
}

/// How many pieces `total` stands for, for counting what is unknown: at least one, and a number
/// that is not sensible (a huge or fractional quantity) counts as it rounds up.
fn pieces(total: f64) -> usize {
    if (1.0..=1e9).contains(&total) {
        total.ceil() as usize
    } else {
        1
    }
}

/// The parts nothing contains and that contain something: the assemblies a person would pick as
/// the root of a bill of materials.
pub fn roots(project: &Project) -> Vec<String> {
    let index = Index::new(project);
    project
        .items
        .iter()
        .filter(|i| i.kind() == Kind::Part && index.is_live(i.id.as_str()))
        .filter(|i| {
            index
                .outbound(i.id.as_str(), LinkKind::Contains)
                .next()
                .is_some()
        })
        .filter(|i| {
            index
                .inbound(i.id.as_str(), LinkKind::Contains)
                .next()
                .is_none()
        })
        .map(|i| i.id.as_str().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexo_core::{Data, Id, Link};

    fn part(p: &mut Project, title: &str, mass: Option<f64>, cost: Option<f64>) -> String {
        let id = p.add_item(Kind::Part, title).unwrap();
        if let Some(Data::Part(x)) = p.item_mut(id.as_str()).map(|i| &mut i.data) {
            x.mass_kg = mass;
            x.unit_cost = cost;
            x.number = format!("N-{title}");
            x.revision = "A".into();
        }
        id.as_str().to_owned()
    }

    fn contains(p: &mut Project, a: &str, b: &str, q: f64) {
        p.add_link(
            Link::new(
                Id::parse(a).unwrap(),
                Id::parse(b).unwrap(),
                LinkKind::Contains,
            )
            .with_quantity(q),
        )
        .unwrap();
    }

    #[test]
    fn quantities_multiply_down_the_tree_and_roll_up() {
        let mut p = Project::new("t");
        let top = part(&mut p, "top", Some(1.0), Some(10.0));
        let sub = part(&mut p, "sub", Some(2.0), Some(5.0));
        let screw = part(&mut p, "screw", Some(0.01), Some(0.1));
        contains(&mut p, &top, &sub, 2.0);
        contains(&mut p, &sub, &screw, 4.0);
        contains(&mut p, &top, &screw, 1.0);
        let b = bom(&p, &top).unwrap();
        let screws = b.flat.iter().find(|f| f.id == screw).unwrap();
        assert_eq!(screws.quantity, 9.0, "2 × 4 under the subassemblies plus 1");
        // top 1 + 2×(sub 2 + 4×0.01) + 1×0.01
        assert!((b.totals.mass_kg - (1.0 + 2.0 * (2.0 + 0.04) + 0.01)).abs() < 1e-12);
        assert!((b.totals.cost - (10.0 + 2.0 * (5.0 + 0.4) + 0.1)).abs() < 1e-12);
        assert_eq!(
            b.lines.first().and_then(|l| l.mass_kg),
            Some(b.totals.mass_kg)
        );
        assert_eq!(b.totals.unknown_mass, 0);
        assert_eq!(roots(&p), vec![top]);
    }

    #[test]
    fn a_missing_value_is_counted_not_taken_as_zero() {
        let mut p = Project::new("t");
        let top = part(&mut p, "top", Some(1.0), None);
        let sub = part(&mut p, "sub", None, Some(2.0));
        contains(&mut p, &top, &sub, 3.0);
        let b = bom(&p, &top).unwrap();
        assert_eq!(b.totals.unknown_mass, 3, "three pieces of sub have no mass");
        assert_eq!(b.totals.unknown_cost, 1);
        assert_eq!(b.lines[0].mass_kg, None);
        assert_eq!(b.lines[0].unit_cost, None);
    }

    #[test]
    fn a_loop_from_a_hostile_file_is_cut_with_a_warning() {
        let mut p = Project::new("t");
        let a = part(&mut p, "a", Some(1.0), Some(1.0));
        let b = part(&mut p, "b", Some(1.0), Some(1.0));
        contains(&mut p, &a, &b, 1.0);
        p.links.push(Link::new(
            Id::parse(&b).unwrap(),
            Id::parse(&a).unwrap(),
            LinkKind::Contains,
        ));
        let out = bom(&p, &a).unwrap();
        assert_eq!(out.lines.len(), 2);
        assert!(out.warnings.iter().any(|w| w.contains("loop")));
    }

    #[test]
    fn a_bad_quantity_and_a_non_part_root_are_refused_gracefully() {
        let mut p = Project::new("t");
        let a = part(&mut p, "a", Some(1.0), Some(1.0));
        let b = part(&mut p, "b", Some(1.0), Some(1.0));
        p.links.push(
            Link::new(
                Id::parse(&a).unwrap(),
                Id::parse(&b).unwrap(),
                LinkKind::Contains,
            )
            .with_quantity(f64::NAN),
        );
        let out = bom(&p, &a).unwrap();
        assert_eq!(out.lines.len(), 1);
        assert_eq!(out.warnings.len(), 1);
        let req = p.add_item(Kind::Requirement, "r").unwrap();
        assert!(bom(&p, req.as_str()).is_err());
        assert!(bom(&p, "nope").is_err());
    }
}
