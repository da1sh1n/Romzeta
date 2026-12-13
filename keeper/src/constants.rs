// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Every constant the crate owns, in one file. Section headers name the module
//! each belongs to.

// ########## KEEPER CONSTANTS ##########

// ========== The Log (run.rs) ==========

/// The keeper's log, inside the cartridge's logs folder.
pub const LOG_FILE: &str = "keeper.log";

// ========== The Keepalive Loop (run.rs) ==========

/// Disk-touch cadence in milliseconds, and how often the game's pid is checked.
pub const KEEPALIVE_INTERVAL_MS: u64 = 10_000;

// ========== The Hidden Window (window.rs) ==========

#[cfg(windows)]
pub const WINDOW_CLASS: &str = "Romzeta.KeeperWindow";
