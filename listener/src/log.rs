// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Resolves where this listener writes its log — beside the exe, or
//! `%LOCALAPPDATA%\Romzeta` when that is not writable, or nowhere — and holds
//! the handle. The writing itself is `common::log`.

// ########## THE LISTENER'S LOG ##########

use std::env;
use std::path::{Path, PathBuf};

use crate::constants::LOG_FILE;

pub struct Log {
    /// `None` means no usable path: the listener runs silently rather than
    /// refusing to start.
    path: Option<PathBuf>,
}

impl Log {
    /// Opens (or creates) the log at `path`, creating parent folders as needed.
    pub fn open(path: PathBuf) -> Log {
        // Proved once here, not per line, so an unwritable log costs nothing
        // per device event.
        if common::log::openAppendable(&path) {
            return Log { path: Some(path) };
        }
        let fallback = fallbackLogPath();
        Log {
            path: common::log::openAppendable(&fallback).then_some(fallback),
        }
    }

    /// Where this log is writing. For the tray menu's "Open log".
    #[cfg(windows)]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Appends one timestamped line. Errors are ignored: a failed write stops
    /// the logging, not the listener.
    pub fn line(&self, message: &str) {
        let Some(path) = &self.path else {
            return;
        };
        common::log::appendLine(path, message);
    }
}

// ========== Where It Writes ==========

/// The log beside the exe in `dir`, so the listener's two files sit in one
/// folder you can open.
pub fn defaultLogPath(dir: &Path) -> PathBuf {
    dir.join(LOG_FILE)
}

/// Where the log goes when the folder beside the exe turns out to be
/// read-only, or when the platform's data folder cannot be named at all.
fn fallbackLogPath() -> PathBuf {
    let temp_name = if cfg!(windows) { "Romzeta" } else { "romzeta" };
    common::paths::romzetaDataDir()
        .unwrap_or_else(|| env::temp_dir().join(temp_name))
        .join(LOG_FILE)
}
