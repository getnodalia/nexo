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
//! Everything Nexo's window needs that is not drawing.
//!
//! The window (`main.rs` and its modules) only draws and collects what the person did. The rest
//! lives here so it can be tested without a display:
//!
//! * [`workspace`]: the open projects, their undo history, selection and cached analyses;
//! * [`commands`]: every action the person can ask for, with its menu place, icon and shortcut;
//! * [`settings`], [`i18n`], [`icon`].

pub mod commands;
pub mod i18n;
pub mod icon;
pub mod settings;
mod spanish;
pub mod workspace;

/// The name in the interface.
pub const NAME: &str = "Nexo";
/// The application id (desktop file, D-Bus names, window class).
pub const APP_ID: &str = "dev.danielmiguelt.Nexo";
