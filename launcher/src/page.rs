// SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the PolyForm Noncommercial
// License 1.0.0. Romzeta comes with NO WARRANTY. See the LICENSE file or
// <https://polyformproject.org/licenses/noncommercial/1.0.0> for details.

//! What the page is handed at load: the initialization script that sets its
//! globals before any of its own scripts run.

// ########## PAGE PAYLOAD ##########

use std::path::Path;

use crate::catalog;
use crate::config::Config;
use crate::constants::MIN_LOADING_AFTER_FAIL;

/// Everything the page needs before its own scripts run, as four globals.
///
/// Handed over this way rather than fetched: `fetch()`ing catalog.json from the
/// page would hit CORS restrictions. serde_json handles escaping, so a color or
/// a game name can hold anything without breaking out of the script.
pub fn initScript(base_dir: &Path, config: &Config, games: &[catalog::Game]) -> String {
    let ui_settings = serde_json::json!({
        "borderGap": config.border_gap,
        "imageGap": config.image_gap,
        "cornerRadius": config.corner_radius,
        // The palette. Everything else the page draws that isn't cover art or
        // one of the two semantic states is one of these or a shade of one.
        "primaryColor": config.primary_color,
        "secondaryColor": config.secondary_color,
        "accentColor": config.accent_color,
        "shadowSize": config.shadow_size,
        "shadowFade": config.shadow_fade,
        "errorBorderColor": config.error_border_color,
        "errorBorderWidth": config.error_border_width,
        "errorTextColor": config.error_text_color,
        "missingSignColor": config.missing_sign_color,
        "missingDim": config.missing_dim,
        "overlayColor": config.overlay_color,
        "loadingRingColor": config.loading_ring_color,
        "loadingTextColor": config.loading_text_color,
        "loadingTextGap": config.loading_text_gap,
        "toolbarColor": config.toolbar_color,
        "scrollbarColor": config.scrollbar_color,
        "cursorColor": config.cursor_color,
        "backgroundEffect": config.background_effect,
        "backgroundEffectColor": config.background_effect_color,
        "coverOpacity": config.cover_opacity,
        // Not a config.toml knob, sent along with the look-and-feel so the page
        // reads one object. Milliseconds, because that is what the page's timers
        // take.
        "minLoadingAfterFail": MIN_LOADING_AFTER_FAIL.as_millis() as u64,
    });

    // The order the covers go in. Handed over raw — the mode as the config had
    // it and both id lists exactly as written — because the page re-sorts live
    // when the order control changes and so has to be able to work all four modes out
    // for itself. It repairs the lists the same way `order::normalize` does; see
    // that module for why the rule is written down twice.
    let order_state = serde_json::json!({
        "mode": config.order_mode,
        "usage": config.usage_order,
        "user": config.user_order,
    });

    format!(
        "window.__GAMES__ = {}; window.__SHOW_CAPTIONS__ = {}; window.__UI__ = {}; \
         window.__ORDER__ = {};",
        catalog::payload(base_dir, games),
        config.show_captions,
        ui_settings,
        order_state
    )
}
