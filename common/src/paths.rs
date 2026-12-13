// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! The PC-side folder Romzeta keeps per-user data in: the game lease, the
//! listener's install and its log. Read with `var_os` rather than `var`,
//! because a non-UTF-8 profile path is still a usable path. Also how any of
//! Romzeta's files is replaced without a half-written state.

// ########## THE USER DATA FOLDER ##########

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// `%LOCALAPPDATA%\Romzeta`, or `None` when the environment does not say where
/// the user's data lives.
///
/// No fallback is baked in, because the callers disagree on purpose: the lease
/// and the listener's log drop to a temp folder so a game still runs and a
/// problem is still recorded, while the installer refuses rather than write a
/// resident service somewhere temporary.
#[cfg(windows)]
pub fn romzetaDataDir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Romzeta"))
}

/// `$XDG_STATE_HOME/romzeta`, else `$HOME/.local/state/romzeta`, else `None`.
#[cfg(not(windows))]
pub fn romzetaDataDir() -> Option<PathBuf> {
    match std::env::var_os("XDG_STATE_HOME") {
        Some(state_home) => Some(PathBuf::from(state_home).join("romzeta")),
        None => std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("romzeta")
        }),
    }
}

// ########## REPLACING A FILE ##########

/// Writes `bytes` to `path` so a reader only ever finds the old file or the
/// whole new one. A drive pulled mid-write leaves the old file and a stray
/// `.tmp` beside it, never a truncated original.
pub fn replaceFile(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);

    let written = (|| {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        // On the drive before the rename makes it the real file.
        file.sync_all()?;
        drop(file);
        // Replaces an existing file on Windows too (MoveFileExW, REPLACE_EXISTING).
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        // The write's own error is the one worth reporting.
        let _ = fs::remove_file(&temp);
    }
    written
}
