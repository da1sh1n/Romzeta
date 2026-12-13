// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! This listener's own `x.y.z` and printing it. The type and parser come from
//! `common::version`.

// ########## THIS LISTENER'S VERSION ##########

use common::version::{Version, parse};

/// This listener's own version, read from its Cargo manifest at compile time.
/// `Cargo.toml` is the only place it is written.
pub fn own() -> Version {
    parse(env!("CARGO_PKG_VERSION"))
        .expect("CARGO_PKG_VERSION is not x.y.z: fix version in listener/Cargo.toml")
}

/// Prints the `--version` line: `x.y.z`, no program name and no `v`.
pub fn print() {
    println!("{}", own());
}
