// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Every constant the crate owns, in one file. Section headers name the module
//! each belongs to.

// ########## TRUST CONSTANTS ##########

// ========== Role Names (lib.rs) ==========

/// The role names `xtask` writes into the trusted comment and `attest` matches
/// against. Defined here, where both the signer and the checker can see them: a
/// disagreement about this string makes a cartridge every listener ignores.
pub const LAUNCHER_ROLE: &str = "romzeta-launcher";
pub const LISTENER_ROLE: &str = "romzeta-listener";
pub const INSTALLER_ROLE: &str = "romzeta-installer";
pub const KEEPER_ROLE: &str = "romzeta-keeper";

// ========== Reading A Signed File (verify.rs) ==========

/// The largest file `verify` reads into memory. A real launcher is a few MiB;
/// anything past this is refused before a byte of it is read, so a huge file
/// on a drive cannot stall or exhaust the listener.
pub const MAX_SIGNED_BYTES: u64 = 256 * 1024 * 1024;

// ========== Stem -> Role (xtask/src/sign.rs) ==========

/// The role for a binary's file stem — `"launcher"`, `"listener"`,
/// `"installer"` or `"keeper"` — or `None` for anything xtask does not sign or
/// verify. `xtask sign` and `xtask verify` both derive the role this way, so
/// the two commands cannot disagree about what a file is.
pub fn roleForStem(stem: &str) -> Option<&'static str> {
    match stem {
        "launcher" => Some(LAUNCHER_ROLE),
        "listener" => Some(LISTENER_ROLE),
        "installer" => Some(INSTALLER_ROLE),
        "keeper" => Some(KEEPER_ROLE),
        _ => None,
    }
}
