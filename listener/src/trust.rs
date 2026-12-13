// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Verifies `<root>/launcher.exe` against the anchors compiled into this build,
//! holding the file open while it is checked, and phrases the refusal when it
//! fails. Reads the bytes; runs nothing.

// ########## IS THIS VOLUME A CARTRIDGE ##########

use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};

use trust::Anchor;

use common::cartridge::LAUNCHER_NAME;

// `ANCHORS: &[Anchor]`, written by build.rs from keys/*.pub and pasted in here at compile time.
// Compiled in rather than read from disk: an anchor sitting in a writable file beside the exe
// would let anything able to edit it grant itself auto-run.
include!(concat!(env!("OUT_DIR"), "/trust_anchors.rs"));

/// A launcher that verified, what vouched for it, and what it says it is.
pub struct Trusted {
    pub path: PathBuf,
    /// Which baked-in key accepted it — `romzeta` or `dev`.
    pub anchor: String,
    /// The `x.y.z` from the signed comment. Authenticated, so it is the
    /// launcher's version without the launcher having been asked.
    pub version: String,
    /// The open handle the bytes were read through, kept alive so the file
    /// cannot be swapped between verifying it and running it. Never read; the
    /// leading `_` marks it as held for its lifetime alone.
    _lock: File,
}

/// Why a volume is not a cartridge worth launching. Every variant ends the same
/// way, but they stay distinct because the log is this program's only
/// diagnostic and "ordinary USB stick" must not read like "someone tampered".
pub enum Refusal {
    /// Launcher missing
    NoLauncher,
    /// Launcher unreadable
    Unreadable(String),
    /// Launcher with unsafe or missing signature.
    Signature(trust::Refusal),
}

impl fmt::Display for Refusal {
    // `fmt` is fixed by the Display trait, so it keeps rustc's spelling.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NoLauncher => write!(f, "no {LAUNCHER_NAME} at the volume root"),
            Refusal::Unreadable(e) => write!(f, "{LAUNCHER_NAME} could not be read: {e}"),
            Refusal::Signature(trust::Refusal::Untrusted) => write!(
                f,
                "{LAUNCHER_NAME} is signed, but not by a key this listener trusts ({})",
                anchorNames()
            ),
            Refusal::Signature(reason) => write!(f, "{LAUNCHER_NAME}: {reason}"),
        }
    }
}

impl Refusal {
    /// The sentence to show the user, or `None` when this refusal is not theirs
    /// to act on. An ordinary drive is not a fault, and a read that failed on a
    /// volume still settling is not one they can answer either.
    pub fn explain(&self) -> Option<String> {
        let reason = match self {
            Refusal::NoLauncher | Refusal::Unreadable(_) => return None,
            Refusal::Signature(trust::Refusal::Unsigned) => format!(
                "The {LAUNCHER_NAME} on this cartridge carries no signature.\n\n\
                Romzeta only starts a launcher signed with a key this PC trusts."
            ),
            Refusal::Signature(trust::Refusal::Malformed(_)) => format!(
                "The signature on this cartridge's {LAUNCHER_NAME} could not be read.\n\n\
                The file is damaged, or the copy onto the cartridge did not finish."
            ),
            Refusal::Signature(trust::Refusal::Untrusted) => format!(
                "This cartridge's {LAUNCHER_NAME} is properly signed, but not by a key this \
                PC trusts.\n\n\
                It trusts: {}.",
                anchorNames()
            ),
            Refusal::Signature(trust::Refusal::WrongRole { expected, found }) => format!(
                "The file at this cartridge's root is a signed {found}, and a {expected} was \
                expected.\n\n\
                It is genuine, but it is not the program that starts a cartridge."
            ),
        };
        Some(reason)
    }
}

/// Verifies `<root>/launcher.exe` against every baked-in anchor, returning the
/// held-open file and what its signature says, or why it was refused.
pub fn verifyLauncher(root: &Path) -> Result<Trusted, Refusal> {
    let path = root.join(LAUNCHER_NAME);
    let (attested, file) =
        trust::verify::verifyAndHold(&path, ANCHORS, trust::constants::LAUNCHER_ROLE).map_err(
            |refusal| match refusal {
                trust::verify::FileRefusal::Missing => Refusal::NoLauncher,
                trust::verify::FileRefusal::Unreadable(e) => Refusal::Unreadable(e),
                trust::verify::FileRefusal::Signature(reason) => Refusal::Signature(reason),
            },
        )?;

    Ok(Trusted {
        path,
        anchor: attested.anchor,
        version: attested.version,
        _lock: file,
    })
}

/// The anchors this build carries, comma-separated, for the log line and --signature`.
pub fn anchorNames() -> String {
    ANCHORS
        .iter()
        .map(|a| a.name)
        .collect::<Vec<_>>()
        .join(", ")
}
