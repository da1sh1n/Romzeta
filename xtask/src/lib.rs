// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Everything the build tool does, minus the command line. A library rather
//! than modules of the binary so `tests/` can reach it: an integration test
//! cannot see inside a `[[bin]]`-only crate.

#![allow(non_snake_case)] // camelCase functions

// ########## THE BUILD TOOL ##########

pub mod constants;
pub mod keys;
pub mod manifest;
pub mod release;
pub mod report;
pub mod sign;
