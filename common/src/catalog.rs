// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Reads and writes `catalog.json` itself. Each caller keeps its own policy
//! for what to do with a read that fails — the installer refuses to overwrite
//! what it could not read, the launcher fails soft — so only the parse and the
//! serialize live here.

#![allow(non_snake_case)] // camelCase functions

// ########## CATALOG.JSON ##########

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::cartridge::{CATALOG_FILE, Entry};

/// Why a catalog that is on the drive could not be turned into rows. The
/// launcher logs a different word for each; the installer only shows the text.
pub enum Damage {
    Unreadable(String),
    Unparsable(String),
}

impl fmt::Display for Damage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Damage::Unreadable(text) | Damage::Unparsable(text) => write!(f, "{text}"),
        }
    }
}

/// Reads an existing cartridge's catalog.
///
/// A missing file is an empty list, not an error: a volume can carry a
/// `.cartridge` marker and no catalog yet. A file that is *there* but
/// unparsable is an error, because overwriting it would throw away a list we
/// couldn't read.
pub fn read(root: &Path) -> Result<Vec<Entry>, Damage> {
    let path = root.join(CATALOG_FILE);
    let json = match fs::read_to_string(&path) {
        Ok(json) => json,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(Damage::Unreadable(format!(
                "{} could not be read: {e}",
                path.display()
            )));
        }
    };
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&json)
        .map_err(|e| Damage::Unparsable(format!("{} is not a valid catalog: {e}", path.display())))
}

/// Writes the catalog, pretty-printed — it is a file people open and edit by
/// hand on a cartridge that is already made.
pub fn write(root: &Path, rows: &[Entry]) -> io::Result<()> {
    let json = serde_json::to_string_pretty(rows)?;
    crate::paths::replaceFile(&root.join(CATALOG_FILE), (json + "\n").as_bytes())
}
