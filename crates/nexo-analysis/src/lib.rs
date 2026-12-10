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
//! What a Nexo project says about itself, computed from the model in `nexo-core`: requirement
//! coverage and the verification matrix, traceability and impact, bills of materials, FMEA
//! tables, comparison with baselines, release gates and exports.
//!
//! Nothing here changes a project, opens a window or reads the clock. Every walk over the links
//! is bounded by `nexo_core::limits`, so a hostile project cannot make an analysis loop or
//! allocate without bound. Results carry what they were computed from, and a number that cannot
//! be known (a part with no mass) is counted as unknown, never taken as zero.

pub mod artifacts;
pub mod baseline;
pub mod bom;
pub mod check;
pub mod coverage;
pub mod evidence;
pub mod export;
pub mod finding;
pub mod fmea;
pub mod gate;
pub mod index;
pub mod sample;
pub mod trace;

pub use finding::{fill, Finding, Rule, Severity};
pub use index::Index;
