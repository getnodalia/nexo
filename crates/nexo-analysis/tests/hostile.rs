// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whatever a file holds, no analysis panics or loops: the model's own methods refuse bad
//! links, but a file can contain them, so the analyses are fed projects built by hand.

use nexo_analysis::{
    baseline, bom, check::check, coverage::coverage, export, fmea::fmea, gate::gate, trace::trace,
};
use nexo_core::{Data, Id, Item, Kind, Link, LinkKind, Project, Rating, State};
use proptest::prelude::*;

fn kind(n: u8) -> Kind {
    Kind::ALL[usize::from(n) % Kind::ALL.len()]
}

fn state(n: u8) -> State {
    State::ALL[usize::from(n) % State::ALL.len()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn no_analysis_panics_on_a_random_project(
        items in prop::collection::vec((0u8..5, 0u8..4, 0u8..12), 0..14),
        links in prop::collection::vec((0usize..16, 0usize..16, 0u8..6, prop::option::of(any::<f64>())), 0..40),
        ratings in prop::collection::vec((any::<u8>(), any::<u8>(), any::<u8>()), 0..4),
    ) {
        let mut p = Project::new("fuzz");
        for (i, (k, s, n)) in items.iter().enumerate() {
            let Ok(id) = Id::parse(&format!("I-{}", i + usize::from(*n % 2))) else { continue };
            let mut item = Item::new(id, format!("t{n}"), Data::empty(kind(*k)));
            item.state = state(*s);
            if let Data::Risk(r) = &mut item.data {
                if let Some((a, b, c)) = ratings.get(i % 4) {
                    r.rating = Rating::new(*a, *b, *c);
                }
            }
            p.items.push(item);
        }
        for (a, b, k, q) in &links {
            let (Ok(from), Ok(to)) = (Id::parse(&format!("I-{a}")), Id::parse(&format!("I-{b}"))) else { continue };
            let mut l = Link::new(from, to, LinkKind::ALL[usize::from(*k) % LinkKind::ALL.len()]);
            l.quantity = *q;
            p.links.push(l);
        }
        let _ = p.capture_baseline("b", "2026-01-01");
        if let Some(i) = p.items.first_mut() { i.title.push('x'); }

        let _ = check(&p);
        let _ = gate(&p);
        let cov = coverage(&p);
        let _ = export::matrix_csv(&cov);
        let _ = export::fmea_csv(&fmea(&p));
        let _ = baseline::compare_latest(&p);
        for item in &p.items {
            let _ = trace(&p, item.id.as_str());
            if let Ok(b) = bom::bom(&p, item.id.as_str()) {
                let _ = export::bom_csv(&b);
            }
        }
        for root in bom::roots(&p) {
            let _ = bom::bom(&p, &root);
        }
    }
}
