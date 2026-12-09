// SPDX-License-Identifier: MIT OR Apache-2.0
//! Identifiers: what links, reports and agents name an item by. `REQ-001`, `PRT-014`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::limits::MAX_ID;

/// A validated identifier: 1 to [`MAX_ID`] ASCII letters, digits, `-`, `_` or `.`, and not
/// starting with `.` or `-`, so it is also safe as a file name or a command-line argument.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(String);

impl Id {
    pub fn parse(text: &str) -> Result<Id, Error> {
        let ok = !text.is_empty()
            && text.len() <= MAX_ID
            && !text.starts_with(['.', '-'])
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if ok {
            Ok(Id(text.to_owned()))
        } else {
            Err(Error::BadId(text.chars().take(MAX_ID + 1).collect()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The number after the last `-` when the part before it is `prefix` (`REQ-014` → 14).
    pub fn number(&self, prefix: &str) -> Option<u64> {
        let (head, tail) = self.0.rsplit_once('-')?;
        if head != prefix {
            return None;
        }
        tail.parse().ok()
    }
}

impl TryFrom<String> for Id {
    type Error = Error;
    fn try_from(value: String) -> Result<Self, Error> {
        Id::parse(&value)
    }
}

impl From<Id> for String {
    fn from(id: Id) -> String {
        id.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Id {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_usual_names() {
        for ok in ["REQ-001", "PRT-14", "a", "x.y_z-1", &"a".repeat(MAX_ID)] {
            assert!(Id::parse(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn refuses_what_is_unsafe_as_a_name() {
        for bad in [
            "",
            " ",
            "a b",
            "../etc",
            "-rf",
            ".hidden",
            "REQ/1",
            "ñ",
            "a\nb",
            &"a".repeat(MAX_ID + 1),
        ] {
            assert!(Id::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn reads_the_number_after_the_prefix() {
        let id = Id::parse("REQ-014").unwrap();
        assert_eq!(id.number("REQ"), Some(14));
        assert_eq!(id.number("PRT"), None);
        assert_eq!(Id::parse("REQ-x").unwrap().number("REQ"), None);
        assert_eq!(Id::parse("REQ").unwrap().number("REQ"), None);
    }

    #[test]
    fn serde_validates() {
        assert!(serde_json::from_str::<Id>("\"OK-1\"").is_ok());
        assert!(serde_json::from_str::<Id>("\"no good\"").is_err());
        assert_eq!(
            serde_json::to_string(&Id::parse("A-1").unwrap()).unwrap(),
            "\"A-1\""
        );
    }
}
