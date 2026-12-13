// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! Everything the installer does, minus the entry point. A library rather than
//! modules of the binary so `tests/` can reach it: an integration test cannot
//! see inside a `[[bin]]`-only crate.

#![allow(non_snake_case)] // camelCase functions

// ########## THE INSTALLER ##########

pub mod app;
pub mod autoplay;
pub mod cartridge;
pub mod catalog;
pub mod clipboard;
pub mod constants;
pub mod copy;
pub mod detect;
pub mod font;
pub mod game;
pub mod image;
pub mod jobs;
pub mod listener;
pub mod payload;
pub mod progress;
pub mod shell;
pub mod steam;
pub mod ui;
pub mod version;
pub mod volume;
pub mod wake;
pub mod work;
