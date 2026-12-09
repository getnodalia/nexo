// SPDX-License-Identifier: MIT OR Apache-2.0
//! Traceability and impact: what an item depends on and what depends on it.
//!
//! A link points from the item that depends to the item depended on ("PRT-003 satisfies
//! REQ-001", "ASM-001 contains PRT-003"). So *downstream* of an item is everything that would
//! need another look if it changed (links that end at it, followed backwards), and *upstream*
//! is what it rests on (links that start at it, followed forwards).

use std::collections::{HashMap, VecDeque};

use nexo_core::limits::{MAX_DEPTH, MAX_ITEMS};
use nexo_core::{Error, LinkKind, Project};
use serde::Serialize;

use crate::index::Index;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reach {
    pub id: String,
    /// Links from the starting item: 1 for a direct neighbour.
    pub depth: usize,
    /// The kind of the link by which it was first reached.
    pub via: LinkKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Trace {
    pub root: String,
    /// What `root` depends on, nearest first.
    pub upstream: Vec<Reach>,
    /// What depends on `root`, nearest first: the impact of changing it.
    pub downstream: Vec<Reach>,
}

/// The upstream and downstream of `id`, breadth first, each item once at its shortest distance.
/// Obsolete items are included (they are history) but are not walked through.
pub fn trace(project: &Project, id: &str) -> Result<Trace, Error> {
    let index = Index::new(project);
    if index.item(id).is_none() {
        return Err(Error::NoItem(id.to_owned()));
    }
    Ok(Trace {
        root: id.to_owned(),
        upstream: walk(&index, id, true),
        downstream: walk(&index, id, false),
    })
}

fn walk(index: &Index<'_>, start: &str, forward: bool) -> Vec<Reach> {
    let mut seen: HashMap<&str, ()> = HashMap::new();
    seen.insert(start, ());
    let mut out = Vec::new();
    let mut queue: VecDeque<(&str, usize)> = VecDeque::new();
    queue.push_back((start, 0));
    while let Some((at, depth)) = queue.pop_front() {
        if depth >= MAX_DEPTH || out.len() >= MAX_ITEMS {
            continue;
        }
        let links: Vec<_> = if forward {
            LinkKind::ALL
                .iter()
                .flat_map(|k| index.outbound(at, *k))
                .collect()
        } else {
            LinkKind::ALL
                .iter()
                .flat_map(|k| index.inbound(at, *k))
                .collect()
        };
        for link in links {
            let next = if forward {
                link.to.as_str()
            } else {
                link.from.as_str()
            };
            if seen.contains_key(next) || index.item(next).is_none() {
                continue;
            }
            seen.insert(next, ());
            out.push(Reach {
                id: next.to_owned(),
                depth: depth + 1,
                via: link.kind,
            });
            if index.is_live(next) {
                queue.push_back((next, depth + 1));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::option_map_unit_fn)]
    use super::*;
    use nexo_core::{Id, Kind, Link, State};

    fn id(s: &str) -> Id {
        Id::parse(s).unwrap()
    }

    fn chain() -> Project {
        let mut p = Project::new("t");
        for _ in 0..2 {
            p.add_item(Kind::Requirement, "r").unwrap();
        }
        p.add_item(Kind::Part, "p").unwrap();
        p.add_item(Kind::Verification, "v").unwrap();
        p.add_link(Link::new(
            id("REQ-002"),
            id("REQ-001"),
            LinkKind::DerivesFrom,
        ))
        .unwrap();
        p.add_link(Link::new(id("PRT-001"), id("REQ-002"), LinkKind::Satisfies))
            .unwrap();
        p.add_link(Link::new(id("VER-001"), id("REQ-002"), LinkKind::Verifies))
            .unwrap();
        p
    }

    #[test]
    fn changing_a_requirement_reaches_everything_built_on_it() {
        let t = trace(&chain(), "REQ-001").unwrap();
        let ids: Vec<_> = t
            .downstream
            .iter()
            .map(|r| (r.id.as_str(), r.depth))
            .collect();
        assert_eq!(ids, vec![("REQ-002", 1), ("PRT-001", 2), ("VER-001", 2)]);
        assert!(t.upstream.is_empty());
        let t = trace(&chain(), "PRT-001").unwrap();
        assert_eq!(
            t.upstream.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            vec!["REQ-002", "REQ-001"]
        );
    }

    #[test]
    fn a_loop_in_a_hostile_file_ends() {
        let mut p = chain();
        // `add_link` refuses loops, so build one the way a file could.
        p.links.push(Link::new(
            id("REQ-001"),
            id("REQ-002"),
            LinkKind::DerivesFrom,
        ));
        let t = trace(&p, "REQ-001").unwrap();
        assert_eq!(t.downstream.len(), 3);
        assert!(trace(&p, "NOPE").is_err());
    }

    #[test]
    fn obsolete_items_show_but_stop_the_walk() {
        let mut p = chain();
        p.item_mut("REQ-002").map(|i| i.state = State::Obsolete);
        let t = trace(&p, "REQ-001").unwrap();
        assert_eq!(t.downstream.len(), 1);
    }
}
