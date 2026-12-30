// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading and writing `.nex` files, which are JSON.

use std::io::Read;
use std::path::Path;

use crate::error::Error;
use crate::limits::{
    clamp, MAX_BASELINES, MAX_CHANGES, MAX_FILE_BYTES, MAX_ITEMS, MAX_LINKS, MAX_TITLE,
};
use crate::project::{Project, FORMAT, VERSION};

/// The extension of a project file.
pub const EXTENSION: &str = "nex";
/// What project files ended in before; those still open.
pub const OLDER_EXTENSION: &str = "nexo";

impl Project {
    /// Parse a project from text. Refuses what is not a Nexo file, what a newer Nexo wrote, and
    /// what is over the limits; texts are cut to their limits.
    pub fn from_json(text: &str) -> Result<Project, Error> {
        let mut project: Project =
            serde_json::from_str(text).map_err(|e| Error::Parse(e.to_string()))?;
        if project.format != FORMAT {
            return Err(Error::NotNexo);
        }
        if project.version > VERSION {
            return Err(Error::Newer(project.version));
        }
        project.check_limits()?;
        project.sanitise();
        Ok(project)
    }

    pub fn to_json(&self) -> Result<String, Error> {
        serde_json::to_string_pretty(self).map_err(|e| Error::Parse(e.to_string()))
    }

    /// Whether the counts are within bounds.
    pub fn check_limits(&self) -> Result<(), Error> {
        let over = |what, n: usize, max| {
            if n > max {
                Err(Error::TooMany { what, max })
            } else {
                Ok(())
            }
        };
        over("items", self.items.len(), MAX_ITEMS)?;
        over("links", self.links.len(), MAX_LINKS)?;
        over("changes", self.changes.len(), MAX_CHANGES)?;
        over("baselines", self.baselines.len(), MAX_BASELINES)?;
        for b in &self.baselines {
            over("items in a baseline", b.items.len(), MAX_ITEMS)?;
            over("links in a baseline", b.links.len(), MAX_LINKS)?;
        }
        Ok(())
    }

    /// Cut every text to its limit and drop numbers that are not numbers.
    fn sanitise(&mut self) {
        clamp(&mut self.name, MAX_TITLE);
        clamp(&mut self.currency, 8);
        clamp(&mut self.description, crate::limits::MAX_TEXT);
        for item in &mut self.items {
            item.clamp();
        }
        for baseline in &mut self.baselines {
            clamp(&mut baseline.name, MAX_TITLE);
            for item in &mut baseline.items {
                item.clamp();
            }
        }
        for change in &mut self.changes {
            clamp(&mut change.title, MAX_TITLE);
            clamp(&mut change.reason, crate::limits::MAX_TEXT);
        }
        // A quantity that is not a usable number counts as absent: one.
        for link in self
            .links
            .iter_mut()
            .chain(self.baselines.iter_mut().flat_map(|b| b.links.iter_mut()))
        {
            link.quantity = link.quantity.filter(|q| q.is_finite() && *q > 0.0);
        }
    }

    /// Read a project file, never more than [`MAX_FILE_BYTES`] of it.
    pub fn read(path: &Path) -> Result<Project, Error> {
        let file = std::fs::File::open(path)?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        if size > MAX_FILE_BYTES {
            return Err(Error::TooBig {
                size,
                max: MAX_FILE_BYTES,
            });
        }
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(Error::TooBig {
                size: bytes.len() as u64,
                max: MAX_FILE_BYTES,
            });
        }
        let text = String::from_utf8(bytes).map_err(|_| Error::Parse("not UTF-8 text".into()))?;
        Project::from_json(&text)
    }

    /// Write the project to `path` through a temporary file next to it, so a failure half way
    /// leaves the old file whole.
    pub fn write(&self, path: &Path) -> Result<(), Error> {
        let text = self.to_json()?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("project.nex");
        let tmp = path.with_file_name(format!(".{name}.tmp"));
        let result =
            std::fs::write(&tmp, text.as_bytes()).and_then(|()| std::fs::rename(&tmp, path));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Kind;
    use crate::link::{Link, LinkKind};

    #[test]
    fn a_project_survives_a_file() {
        let mut p = Project::new("Rover");
        let r = p.add_item(Kind::Requirement, "Drive").unwrap();
        let a = p.add_item(Kind::Part, "Axle").unwrap();
        p.add_link(Link::new(a, r, LinkKind::Satisfies)).unwrap();
        p.capture_baseline("v1", "2026-12-09").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rover.nex");
        p.write(&path).unwrap();
        assert_eq!(Project::read(&path).unwrap(), p);
        assert!(!dir.path().join(".rover.nex.tmp").exists());
    }

    #[test]
    fn what_is_not_nexo_or_is_too_new_is_refused_with_a_reason() {
        assert_eq!(
            Project::from_json(r#"{"format":"other","version":1,"name":"x"}"#),
            Err(Error::NotNexo)
        );
        assert_eq!(
            Project::from_json(r#"{"format":"nexo","version":99,"name":"x"}"#),
            Err(Error::Newer(99))
        );
        assert!(matches!(
            Project::from_json("not json"),
            Err(Error::Parse(_))
        ));
        assert!(matches!(Project::from_json("{}"), Err(Error::Parse(_))));
        assert!(matches!(
            Project::from_json(
                r#"{"format":"nexo","version":1,"name":"x","items":[{"id":"bad id","title":"t","kind":"part"}]}"#
            ),
            Err(Error::Parse(_))
        ));
    }

    #[test]
    fn a_file_over_the_size_limit_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.nex");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_FILE_BYTES + 1).unwrap();
        assert!(matches!(Project::read(&path), Err(Error::TooBig { .. })));
        assert!(matches!(
            Project::read(&dir.path().join("none.nex")),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn long_texts_and_bad_numbers_are_tamed_on_reading() {
        let long = "x".repeat(crate::limits::MAX_TITLE + 50);
        let text = format!(
            r#"{{"format":"nexo","version":1,"name":"{long}","items":[
                {{"id":"PRT-1","title":"a","kind":"part","mass_kg":-4}},
                {{"id":"PRT-2","title":"b","kind":"part"}}],
              "links":[{{"from":"PRT-1","to":"PRT-2","kind":"contains","quantity":-2}}]}}"#
        );
        let p = Project::from_json(&text).unwrap();
        assert_eq!(p.name.chars().count(), crate::limits::MAX_TITLE);
        assert_eq!(
            p.item("PRT-1")
                .and_then(|i| i.part())
                .and_then(|x| x.mass_kg),
            None
        );
        assert_eq!(p.links[0].quantity, None);
    }

    #[test]
    fn a_hostile_nesting_depth_is_an_error_not_a_stack_overflow() {
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert!(matches!(Project::from_json(&deep), Err(Error::Parse(_))));
    }

    #[test]
    fn a_project_saved_under_the_older_extension_still_opens() {
        let p = Project::new("Rover");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("rover.{OLDER_EXTENSION}"));
        p.write(&path).unwrap();
        assert_eq!(EXTENSION, "nex");
        assert_eq!(Project::read(&path).unwrap(), p);
    }
}
