// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! The shape of this installer's own version number.

#![allow(non_snake_case)] // camelCase functions

// ########## THIS INSTALLER'S VERSION ##########

mod common;

use common::{checks, runTest};

#[test]
fn our_version_is_a_bare_three_part_number() {
    runTest(|| {
        // The same shape the launcher and listener print. Nothing parses the
        // installer's, but three programs answering one question three ways is
        // how the one that *is* parsed eventually drifts.
        let version = env!("CARGO_PKG_VERSION");

        let mut proved = checks();
        proved.expect(
            ::common::version::parse(version).is_some(),
            "the version is a bare x.y.z",
        );
        proved.verdict()
    });
}
