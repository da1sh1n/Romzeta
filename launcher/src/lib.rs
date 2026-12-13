// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Everything the launcher does, minus the entry point. A library rather than
//! modules of the binary so `tests/` can reach it: an integration test cannot
//! see inside a `[[bin]]`-only crate.

#![allow(non_snake_case)] // camelCase functions

// ########## THE LAUNCHER ##########

pub mod assets;
pub mod catalog;
pub mod config;
pub mod constants;
pub mod content;
pub mod game_output;
pub mod instance;
pub mod ipc;
pub mod keeper;
pub mod launch;
pub mod order;
pub mod page;
pub mod steam;
pub mod ui;
pub mod window;

#[cfg(windows)]
pub mod tray;
