// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files made in other Nodalia apps, linked by path: whether they are still there and whether
//! they changed since they were linked. Nexo only reads them, to hash them.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use nexo_core::Project;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Largest file hashed, in bytes. Bigger files are reported as unreadable rather than read.
pub const MAX_HASH_BYTES: u64 = 4 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The file is there and matches the checksum taken when it was linked.
    Unchanged,
    /// The file is there and differs from that checksum.
    Changed,
    /// The file is there but no checksum was taken yet.
    Unhashed,
    Missing,
    /// It is not a regular file, is too big, or cannot be read.
    Unreadable,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Unchanged => "Unchanged",
            Status::Changed => "Changed",
            Status::Unhashed => "Not recorded",
            Status::Missing => "Missing",
            Status::Unreadable => "Unreadable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    pub id: String,
    pub path: String,
    pub status: Status,
    /// The checksum of the file as it is now, when it could be read.
    pub hash: Option<String>,
}

/// The file `path` names, relative to `base` (the folder of the `.nexo` file) unless it is
/// absolute. An empty path has no file.
pub fn resolve(base: &Path, path: &str) -> Option<PathBuf> {
    let path = path.trim();
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    // A relative path stays under the project's folder: no `..`.
    if p.components()
        .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return None;
    }
    Some(base.join(p))
}

/// The SHA-256 of a regular file, in lower-case hex, read in blocks.
pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    if meta.len() > MAX_HASH_BYTES {
        return Err(std::io::Error::other("the file is too big to checksum"));
    }
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if let Some(chunk) = buf.get(..n) {
            hasher.update(chunk);
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The state of every artifact in the project, in project order.
pub fn check_artifacts(project: &Project, base: &Path) -> Vec<Report> {
    project
        .items
        .iter()
        .filter_map(|item| item.artifact().map(|a| (item, a)))
        .map(|(item, a)| {
            let id = item.id.as_str().to_owned();
            let path = a.path.clone();
            let Some(file) = resolve(base, &a.path) else {
                return Report {
                    id,
                    path,
                    status: Status::Missing,
                    hash: None,
                };
            };
            if !file.exists() {
                return Report {
                    id,
                    path,
                    status: Status::Missing,
                    hash: None,
                };
            }
            match hash_file(&file) {
                Err(_) => Report {
                    id,
                    path,
                    status: Status::Unreadable,
                    hash: None,
                },
                Ok(hash) => {
                    let status = if a.hash.trim().is_empty() {
                        Status::Unhashed
                    } else if a.hash.trim().eq_ignore_ascii_case(&hash) {
                        Status::Unchanged
                    } else {
                        Status::Changed
                    };
                    Report {
                        id,
                        path,
                        status,
                        hash: Some(hash),
                    }
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexo_core::{Data, Kind};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexo-art-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_hash_is_sha256_and_a_change_is_noticed() {
        let dir = temp("hash");
        std::fs::write(dir.join("a.dxf"), b"abc").unwrap();
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(hash_file(&dir.join("a.dxf")).unwrap(), known);

        let mut p = Project::new("t");
        let id = p.add_item(Kind::Artifact, "plan").unwrap();
        if let Some(Data::Artifact(a)) = p.item_mut(id.as_str()).map(|i| &mut i.data) {
            a.path = "a.dxf".into();
        }
        assert_eq!(check_artifacts(&p, &dir)[0].status, Status::Unhashed);
        if let Some(Data::Artifact(a)) = p.item_mut(id.as_str()).map(|i| &mut i.data) {
            a.hash = known.to_uppercase();
        }
        assert_eq!(check_artifacts(&p, &dir)[0].status, Status::Unchanged);
        std::fs::write(dir.join("a.dxf"), b"abcd").unwrap();
        assert_eq!(check_artifacts(&p, &dir)[0].status, Status::Changed);
        std::fs::remove_file(dir.join("a.dxf")).unwrap();
        assert_eq!(check_artifacts(&p, &dir)[0].status, Status::Missing);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_that_escape_the_folder_or_are_not_files_are_not_followed() {
        let dir = temp("escape");
        assert_eq!(resolve(&dir, "../secret"), None);
        assert_eq!(resolve(&dir, "a/../../b"), None);
        assert_eq!(resolve(&dir, ""), None);
        assert_eq!(resolve(&dir, "a\0b"), None);
        assert_eq!(resolve(&dir, "sub/x.dxf"), Some(dir.join("sub/x.dxf")));
        assert!(hash_file(&dir).is_err(), "a folder is not a file");

        let mut p = Project::new("t");
        let id = p.add_item(Kind::Artifact, "dir").unwrap();
        if let Some(Data::Artifact(a)) = p.item_mut(id.as_str()).map(|i| &mut i.data) {
            a.path = ".".into();
        }
        assert_eq!(check_artifacts(&p, &dir)[0].status, Status::Unreadable);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
