// SPDX-License-Identifier: MIT OR Apache-2.0
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
//! The model of an engineering project's life cycle, with no window and no clock.
//!
//! A [`Project`] holds [`Item`]s (requirements, parts, verifications, risks and artifacts of the
//! other Nodalia apps), the typed [`Link`]s between them, the engineering [`Change`]s that
//! authorise edits and the [`Baseline`]s that freeze a state to compare against. It is saved as
//! a `.nexo` file, plain JSON.
//!
//! Everything read from a file is hostile: sizes are capped ([`limits`]), identifiers are
//! validated ([`Id`]), numbers are checked, and nothing here panics. What the model says about a
//! project (coverage, impact, bills of materials, gates) is computed by `nexo-analysis`.

pub mod edit;
pub mod error;
pub mod id;
pub mod io;
pub mod item;
pub mod lifecycle;
pub mod limits;
pub mod link;
pub mod project;

pub use error::Error;
pub use id::Id;
pub use item::{
    App, Artifact, Class, Cmp, Data, Evidence, Item, Kind, Method, Outcome, Part, Priority, Rating,
    Requirement, Risk, Sourcing, Target, Verification,
};
pub use lifecycle::{Blocker, State};
pub use link::{Link, LinkKind};
pub use project::{Baseline, Change, ChangeState, Project, FORMAT, VERSION};
