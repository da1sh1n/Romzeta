// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Writes `logs/launcher.log` through a small handle, and opens the per-game
//! `out.log` and `err.log` a launched process is given. Errors are discarded.

// ########## THE LAUNCHER LOG AND GAME OUTPUT ##########

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use common::cartridge as contract;

use crate::catalog::Game;
use crate::constants::LOG_FILE;

// ========== The Launcher's Own Log ==========

/// A resolved path to `logs/launcher.log` under a cartridge root, so a caller
/// appends lines without re-deriving `base.join(LOG_FILE)` each time.
pub struct Log {
    path: PathBuf,
}

impl Log {
    /// Resolves the log path under `base`.
    pub fn open(base: &Path) -> Log {
        Log {
            path: base.join(LOG_FILE),
        }
    }

    /// Appends one timestamped line. Errors are ignored: a failed write costs
    /// nothing but the log line itself.
    pub fn line(&self, message: &str) {
        common::log::appendLine(&self.path, message);
    }
}

// ========== Per-Game Output ==========

/// Fresh stdout/stderr files for `game`, so a game that prints why it died
/// leaves that behind. Truncated per launch, so what is in them is always the
/// current run.
///
/// Falls back to discarding the output when the files cannot be opened — no
/// game goes unlaunched over a log.
pub fn gameOutput(base: &Path, game: &Game) -> (Stdio, Stdio) {
    let dir = base
        .join(contract::LOGS_DIR)
        // The folder the game lives in, not its display name: two names can
        // slug alike, and a rename would strand the old logs.
        .join(contract::slugOf(&game.exe).unwrap_or_else(|| contract::slug(&game.name)));
    if fs::create_dir_all(&dir).is_err() {
        return (Stdio::null(), Stdio::null());
    }
    // A closure because both handles want identical treatment, and `Stdio` is
    // not `Clone` so the two cannot come from one value.
    let open = |name: &str| {
        File::create(dir.join(name))
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null())
    };
    (open("out.log"), open("err.log"))
}
