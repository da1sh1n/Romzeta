// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! This crate's end of `testkit`, and the listener's own log opened where it
//! wants it. Not a test target — a bare `common.rs` here would be compiled
//! as one.

// Each test binary in this directory compiles this module whole, so anything
// only one of them uses is dead code — or an unused re-export — in the others.
#![allow(dead_code, unused_imports)]

// ########## THIS CRATE'S TEST HARNESS ##########

testkit::harness!();

use listener::log::Log;

/// The listener's log, pointed where testkit keeps this run's copy.
pub fn appLog() -> Log {
    Log::open(Some(appLogPath()))
}
