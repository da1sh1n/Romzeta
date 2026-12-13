// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! The handful of looks every screen reaches for: a colored one-liner, a bold
//! label standing in for a heading, and the boxed group around a related
//! cluster of controls.

// ########## SHARED WIDGETS ##########

use super::{BAD, GOOD, WARN};

/// A warning line — something to notice, not something broken.
pub fn warn(ui: &mut egui::Ui, text: impl Into<egui::RichText>) -> egui::Response {
    ui.colored_label(WARN, text)
}

/// Something that stops the current action.
pub fn bad(ui: &mut egui::Ui, text: impl Into<egui::RichText>) -> egui::Response {
    ui.colored_label(BAD, text)
}

/// Confirms something is fine as it is.
pub fn ok(ui: &mut egui::Ui, text: impl Into<egui::RichText>) -> egui::Response {
    ui.colored_label(GOOD, text)
}

/// A bold one-line label standing in for a heading — this wizard has no
/// smaller text style to reach for.
pub fn heading(ui: &mut egui::Ui, text: impl AsRef<str>) -> egui::Response {
    ui.label(egui::RichText::new(text.as_ref()).strong())
}

/// The boxed group every related cluster of controls sits in.
pub fn card<R>(
    ui: &mut egui::Ui,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::group(ui.style()).show(ui, contents)
}
