// SPDX-License-Identifier: MIT OR Apache-2.0
//! What can go wrong with a project, in words a person or an agent can act on.

use crate::item::Kind;
use crate::lifecycle::{Blocker, State};
use crate::link::LinkKind;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("`{0}` is not a valid identifier: use 1 to {max} letters, digits, `-`, `_` or `.`", max = crate::limits::MAX_ID)]
    BadId(String),
    #[error("{0} already exists")]
    Duplicate(String),
    #[error("there is no item {0}")]
    NoItem(String),
    #[error("{item} is not a {expected}")]
    WrongKind { item: String, expected: Kind },
    #[error("there is no change {0}")]
    NoChange(String),
    #[error("there is no baseline {0}")]
    NoBaseline(String),
    #[error("a {kind} link cannot go from a {from} to a {to}")]
    LinkNotAllowed {
        kind: LinkKind,
        from: Kind,
        to: Kind,
    },
    #[error("an item cannot link to itself ({0})")]
    SelfLink(String),
    #[error("{from} is already linked to {to} that way")]
    DuplicateLink { from: String, to: String },
    #[error("that link would make {0} depend on itself through a loop")]
    Cycle(String),
    #[error("a quantity must be a number above zero, not {0}")]
    BadQuantity(f64),
    #[error("{item} cannot go from {from} to {to}")]
    Transition {
        item: String,
        from: State,
        to: State,
    },
    #[error("{item} cannot be released yet: {}", list(.blockers))]
    Blocked {
        item: String,
        blockers: Vec<Blocker>,
    },
    #[error("the project is over the limit of {what} ({max})")]
    TooMany { what: &'static str, max: usize },
    #[error("the file is {size} bytes, over the limit of {max}")]
    TooBig { size: u64, max: u64 },
    #[error("this is not a Nexo file")]
    NotNexo,
    #[error("this file was saved by a newer Nexo (format {0}); update Nexo to open it")]
    Newer(u32),
    #[error("the file is not valid: {0}")]
    Parse(String),
    #[error("{0}")]
    Io(String),
}

fn list(blockers: &[Blocker]) -> String {
    blockers
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
