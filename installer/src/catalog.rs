// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! Writes and reads `catalog.json`. The slugs and cartridge paths its entries
//! hold are `common::cartridge`'s job; this file builds catalog strings out of
//! them.

// ########## CATALOG.JSON ##########

use std::path::{Component, Path};

use common::cartridge as contract;

/// Field names and types match the launcher's `Game` exactly; it is a hard
/// error there if they don't. Re-exported so `installer::catalog::Entry` keeps
/// resolving for callers outside this block's remit.
pub use contract::Entry;

/// The wizard must refuse to overwrite a catalog it could not read, so the
/// parse error surfaces here rather than being swallowed.
pub fn read(root: &Path) -> Result<Vec<Entry>, String> {
    common::catalog::read(root).map_err(|damage| damage.to_string())
}

/// Pretty-printed, trailing newline: the same file a finished cartridge is
/// hand-edited by.
pub fn write(root: &Path, entries: &[Entry]) -> std::io::Result<()> {
    common::catalog::write(root, entries)
}

/// `games/<slug>/<exe>` for the catalog's `exe` field.
pub fn exePath(slug: &str, exeRelative: &Path) -> String {
    format!(
        "{}/{slug}/{}",
        contract::GAMES_DIR,
        toRelativeString(exeRelative)
    )
}

/// `images/<game_id>.<ext>` for the catalog's `image` field.
///
/// The extension is kept from the file the user picked rather than forced to
/// `.png`: the launcher hands the path to the webview, which goes by content and
/// not by name, and renaming a `.jpg` to `.png` only makes the cartridge harder
/// to understand later.
pub fn imagePath(game_id: &str, source: &Path) -> String {
    let ext = source
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| "png".into());
    format!("{}/{game_id}.{ext}", contract::IMAGES_DIR)
}

/// A path relative to something, as the catalog spells it: `/` separators, no
/// leading `./`.
pub fn toRelativeString(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(part) => Some(part.to_string_lossy().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}
