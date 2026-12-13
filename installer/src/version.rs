// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Answers `--version`, `--signature` and `--help`, and reports the version of
//! the launcher embedded in this exe.

// ########## VERSION AND COMMAND LINE ##########

use common::version::{Version, parse};

use crate::payload;

/// The version of the launcher this installer carries, from a constant
/// `build.rs` reads out of `../launcher/Cargo.toml`.
///
/// `None` only under the `ROMZETA_PAYLOAD_OPTIONAL` escape hatch, where there
/// is no real launcher to compare against anyway.
pub fn bundled() -> Option<Version> {
    parse(payload::LAUNCHER_VERSION)
}

/// The version of the keeper this installer carries — same rule as
/// [`bundled`], read from `../keeper/Cargo.toml` rather than the built exe.
pub fn bundledKeeper() -> Option<Version> {
    parse(payload::KEEPER_VERSION)
}

/// Answers `--version` / `--signature` / `--help` if any were passed. `true`
/// means the program has said its piece and should exit now.
///
/// Nothing probes the installer the way the listener probes a launcher — it is
/// the one program no other program runs. It answers anyway, because the person
/// who just downloaded a setup exe is entitled to ask what it is and who signed
/// it.
pub fn handled() -> bool {
    // The version is passed in rather than read inside `common`, because
    // `env!` expands to whichever crate *writes* it.
    let own = env!("CARGO_PKG_VERSION");
    common::version::handled(
        own,
        Some(&format!(
            "Romzeta installer {own}\n\n\
             Run it with no arguments to open the installer.\n  \
             --version    print x.y.z\n  \
             --signature  print this exe's signature"
        )),
    )
}
