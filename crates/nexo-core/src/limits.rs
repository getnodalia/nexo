// SPDX-License-Identifier: MIT OR Apache-2.0
//! The sizes a project may have. A file that exceeds them is refused with an error naming the
//! limit, so a hostile file cannot make the app allocate without bound.

/// Largest `.nexo` file read, in bytes.
pub const MAX_FILE_BYTES: u64 = 32 << 20;
/// Most items in a project.
pub const MAX_ITEMS: usize = 100_000;
/// Most links in a project.
pub const MAX_LINKS: usize = 400_000;
/// Most changes, and most baselines.
pub const MAX_CHANGES: usize = 10_000;
/// Most baselines. Each one holds a copy of the project, so this is lower.
pub const MAX_BASELINES: usize = 64;
/// Longest identifier, in characters.
pub const MAX_ID: usize = 64;
/// Longest title, in characters.
pub const MAX_TITLE: usize = 300;
/// Longest free text (description, rationale, evidence…), in characters.
pub const MAX_TEXT: usize = 20_000;
/// Most tags on an item, and longest tag.
pub const MAX_TAGS: usize = 32;
pub const MAX_TAG: usize = 48;
/// Most evidence runs one verification keeps, and most cautions one run keeps.
pub const MAX_RUNS: usize = 500;
pub const MAX_CAVEATS: usize = 32;
/// Deepest nesting walked in a hierarchy (derived requirements, assemblies).
pub const MAX_DEPTH: usize = 64;
/// Most lines an indented bill of materials may have once quantities are multiplied out.
pub const MAX_BOM_LINES: usize = 100_000;

/// `text` cut to at most `max` characters, on a character boundary.
pub fn clamp(text: &mut String, max: usize) {
    if let Some((at, _)) = text.char_indices().nth(max) {
        text.truncate(at);
    }
}
