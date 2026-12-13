// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! This crate's end of `testkit`. Not a test target — a bare `common.rs` here
//! would be compiled as one.

// Each test binary in this directory compiles this module whole, so anything
// only one of them uses is dead code — or an unused re-export — in the others.
#![allow(dead_code, unused_imports)]

// ########## THIS CRATE'S TEST HARNESS ##########

testkit::harness!();
