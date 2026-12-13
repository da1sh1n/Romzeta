// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

#![allow(non_snake_case)] // camelCase functions

//! Build script. Embeds FileDescription/ProductName so Task Manager shows
//! "Romzeta Launcher" instead of the bare filename.

// ########## EMBEDDING VERSION INFO ##########

include!("../build_support/embed_resources.rs");

fn main() {
    embedResources("Romzeta Launcher", None);
    hardenDllSearch();
}
