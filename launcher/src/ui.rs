// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! Builds the window and the webview in it, injects config and catalog as page
//! globals, handles the four IPC messages, and runs the event loop.
//!
//! ```text
//! close             the close button
//! hide              the page's outro finished; a game is up
//! launch:<id>       a cover was chosen
//! mode:<name>       the order control changed; one of `order::MODES`
//! order:<a,b,c>     covers were dragged into a new order in arrange mode
//! ```

// ########## WINDOW, WEBVIEW AND IPC ##########

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Instant;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

use crate::catalog;
use crate::config::Config;
use crate::constants::*;
use crate::window;
use crate::{assets, config, keeper, launch, order, tray};

/// `pub` so `tray` can send `TrayRestoreRequested` back into
/// this event loop.
pub enum UserEvent {
    CloseRequested,
    /// The page has finished its outro over a game that came up.
    HideRequested,
    /// A left-click or "Open Romzeta" on the tray icon: bring the window back.
    TrayRestoreRequested,
    /// How a launch ended, on its way from the worker thread in `launch.rs`
    /// back to the page. `ok` means the game is up — the launcher's cue to get
    /// out of its way; otherwise `message` is the line to put under the cover.
    LaunchOutcome {
        index: usize,
        ok: bool,
        message: String,
        pid: Option<u32>,
        /// Where keeper should tick this game's playtime counter. `None`
        /// when the launch failed, or the catalog entry isn't shaped like
        /// `games/<game_id>/…` for `catalog::gameDir` to resolve.
        playtime: Option<PathBuf>,
    },
}

/// Opens the launcher window and runs until it closes.
pub fn run(base_dir: &Path) -> wry::Result<()> {
    let config = config::load(base_dir);
    let games = catalog::load(base_dir);
    let initScript = initScript(base_dir, &config, &games);

    // WebView2's user-data folder is the engine's only on-disk footprint. We
    // point it at assets/, so the engine drops its (fixed-name) EBWebView
    // cache folder in there beside the cover art rather than in the
    // cartridge root. content::ensureLayout pre-creates it so it's present
    // from the first launch.
    //
    // Worth knowing before reaching for `rm -rf`: EBWebView is regenerable
    // cache and images/ next to it is not, so assets/ as a whole is NOT safe
    // to delete even though one of its two children always is.
    let mut web_context = WebContext::new(Some(base_dir.join("assets")));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let (window_width, window_height) = window::size(
        &event_loop,
        games.len(),
        config.image_gap,
        config.border_gap,
    );
    let show_console_window = config.show_console_window;

    let window = WindowBuilder::new()
        .with_title("Romzeta Launcher")
        // Logical (CSS) pixels, so the size matches the units the page's CSS
        // uses; the OS scales to this monitor's DPI. The page then fits the
        // covers into this size.
        .with_inner_size(LogicalSize::new(window_width, window_height))
        .with_resizable(false)
        .with_decorations(false)
        .with_always_on_top(false)
        .build(&event_loop)
        .expect("failed to create window");

    // Before it is shown at its final place, so the shape is never seen
    // changing. Undecorated windows are bare rectangles otherwise.
    window::roundCorners(&window, config.window_corner_radius);
    window::center(&window);
    // Only now, once it is the size and in the place it will stay: raising a
    // window that is still being moved shows the move.
    window::raise(&window);

    // Before `proxy` is moved into the IPC handler below: the tray icon's
    // own window needs a clone to send `TrayRestoreRequested` back here.
    if !tray::init(proxy.clone()) {
        common::log::appendLine(
            &base_dir.join(LOG_FILE),
            "failed to create the tray icon window; continuing without one",
        );
    }

    let base_for_launch = base_dir.to_path_buf();
    let base_for_protocol = base_dir.to_path_buf();
    // The IPC handler and the event loop both write settings, and they are two
    // different closures with two different lifetimes — hence two copies of the
    // path rather than one shared one.
    let base_for_settings = base_dir.to_path_buf();
    let base_for_usage = base_dir.to_path_buf();
    // Read once here so the event loop can promote into it without re-reading
    // config.toml on the way out. Nothing else writes these while we run: the
    // single-instance mutex means there is no second launcher, and the page can
    // only reach the file through the messages below.
    let mut usage_order = config.usage_order.clone();
    let game_count = games.len();

    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_custom_protocol("app".into(), move |_webview_id, request| {
            assets::handleRequest(&base_for_protocol, request)
        })
        .with_url("app://localhost")
        .with_initialization_script(initScript)
        .with_additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --disable-gpu --disable-extensions --disable-background-networking \
             --disable-backgrounding-occluded-windows --disable-breakpad \
             --disable-component-update --disable-default-apps --disable-sync \
             --no-default-browser-check --renderer-process-limit=1",
        )
        .with_background_color(backgroundRgba(&config.primary_color))
        .with_ipc_handler(move |request| {
            let body = request.body().as_str();
            if body == "close" {
                let _ = proxy.send_event(UserEvent::CloseRequested);
                return;
            }
            if body == "hide" {
                let _ = proxy.send_event(UserEvent::HideRequested);
                return;
            }

            // The order control. Checked against the four names rather than
            // stored as given: a mode this launcher doesn't know is a bug on the
            // page's side, and writing it down would turn one bad message into a
            // config that reads wrong forever.
            if let Some(mode) = body.strip_prefix("mode:") {
                if order::isMode(mode) {
                    config::store(&base_for_settings, "order_mode", mode.into());
                }
                return;
            }

            // A drag in arrange mode, as the ids in their new left-to-right
            // order. Normalized before storing, so whatever the page sends is
            // written down as a complete, duplicate-free permutation — the file
            // never holds a list a later run has to repair.
            if let Some(list) = body.strip_prefix("order:") {
                let sent: Vec<usize> = list
                    .split(',')
                    .filter_map(|id| id.trim().parse::<usize>().ok())
                    .collect();
                let normalized = order::normalize(&sent, game_count);
                config::store(&base_for_settings, "user_order", config::ids(&normalized));
                return;
            }

            let Some(index) = body.strip_prefix("launch:") else {
                return;
            };
            let Ok(index) = index.parse::<usize>() else {
                return;
            };
            let Some(game) = games.get(index) else {
                return;
            };

            // The whole launch goes to a worker thread, which reports back
            // through the same proxy the close button uses. Not one step of it
            // may happen here: a game flagged `steam` waits up to STEAM_WAIT for
            // the client before anything is even spawned, and blocking the UI
            // thread would freeze the very animation that exists to show the
            // player something is happening.
            let proxy = proxy.clone();
            let base = base_for_launch.clone();
            let game = game.clone();
            thread::spawn(move || {
                let (ok, message, pid, playtime) =
                    match launch::run(&base, &game, show_console_window) {
                        launch::Outcome::Started(pid) => {
                            let playtime = common::cartridge::gameDir(&base, &game.exe)
                                .map(|dir| dir.join(common::cartridge::PLAYTIME_FILE));
                            (true, String::new(), Some(pid), playtime)
                        }
                        launch::Outcome::Failed(message) => (false, message, None, None),
                    };
                let _ = proxy.send_event(UserEvent::LaunchOutcome {
                    index,
                    ok,
                    message,
                    pid,
                    playtime,
                });
            });
        })
        .build(&window)?;

    // Set once a game is confirmed up: the page is playing its outro and will
    // ask to go, and this is the deadline by which we go regardless.
    let mut hide_deadline: Option<Instant> = None;
    // Raised by whichever of those two arrives first, and lowered again at the
    // end of the pass that acts on it — the launcher can be brought back from
    // the taskbar and start a second game.
    let mut hiding = false;
    // Latches on the first request to quit. Control flow is decided at the end
    // of every pass, and tao keeps delivering events (window teardown, redraw
    // bookkeeping) after Exit is asked for — without this latch one of those
    // passes overwrites Exit with Wait, and the launcher lives on as a
    // process with no window, still holding the single-instance mutex.
    let mut exiting = false;
    // The end of the grace period window::raise opened. Cleared once it has been
    // acted on, so the drop happens exactly once.
    let mut topmost_until = Some(Instant::now() + TOPMOST_GRACE);

    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(UserEvent::CloseRequested) => {
                exiting = true;
                tray::remove();
            }
            Event::UserEvent(UserEvent::HideRequested) => hiding = true,
            Event::UserEvent(UserEvent::TrayRestoreRequested) => {
                window.set_visible(true);
                window::raise(&window);
                topmost_until = Some(Instant::now() + TOPMOST_GRACE);
                tray::remove();
            }
            Event::UserEvent(UserEvent::LaunchOutcome {
                index,
                ok,
                message,
                pid,
                playtime,
            }) => {
                // The page decides what this looks like: finish the spinner and
                // close on success, or unwind the transition and mark the cover
                // on failure. Guarded with `&&` so a page without the hook (an
                // older index.html) fails silently instead of throwing.
                let script = format!(
                    "window.__launchOutcome && window.__launchOutcome({index}, {ok}, {});",
                    serde_json::Value::String(message)
                );
                let _ = webview.evaluate_script(&script);
                if ok {
                    if let Some(pid) = pid {
                        if pid > 0 {
                            if let Err(error) =
                                keeper::spawn(&base_for_usage, pid, playtime.as_deref())
                            {
                                common::log::appendLine(
                                    &base_for_usage.join(LOG_FILE),
                                    &format!(
                                        "failed to start detached keeper for pid {pid}: {error}"
                                    ),
                                );
                            }
                        }
                    }
                    // "Last opened" means opened, not attempted: a game that
                    // failed to start has told the player nothing about what
                    // they want to play next, and pushing it to the front of the
                    // row would be the launcher drawing the wrong conclusion
                    // from its own failure.
                    //
                    // Written here, while the page plays its outro, rather than
                    // on the way out — a launcher killed during the outro has
                    // still recorded what it started. A few hundred bytes onto
                    // a stick, and nothing waits on the result.
                    usage_order = order::promote(&usage_order, game_count, index);
                    config::store(&base_for_usage, "usage_order", config::ids(&usage_order));
                    hide_deadline = Some(Instant::now() + LAUNCH_HIDE_FALLBACK);
                }
            }
            _ => {}
        }

        // Rebuilt on every pass rather than set once: while a deadline is
        // armed the loop has to wake up at it, and the wake-up itself is what
        // acts on it. (`webview` and `window` are both kept alive here for the
        // window's lifetime; `window` is also what the topmost drop needs.)
        // Let-chains: bind the deadline and test it in one condition, so an
        // unarmed `None` and a deadline not yet reached take the same path.
        if let Some(deadline) = hide_deadline
            && Instant::now() >= deadline
        {
            hiding = true;
        }
        if let Some(deadline) = topmost_until
            && Instant::now() >= deadline
        {
            window::dropTopmost(&window);
            topmost_until = None;
        }
        if hiding {
            hiding = false;
            // Disarmed here rather than left to expire, so the page's request
            // and the backstop can't minimize the same launch twice.
            hide_deadline = None;
            topmost_until = None;
            window::hide(&window);
            if !tray::show() {
                common::log::appendLine(
                    &base_for_usage.join(LOG_FILE),
                    "failed to add the tray icon; continuing without one",
                );
            }
            // Off screen is the only moment the outro can be torn down without
            // being seen unwinding.
            let _ = webview.evaluate_script("window.__launchReset && window.__launchReset();");
        }
        *control_flow = if exiting {
            ControlFlow::Exit
        } else {
            // Whichever is sooner: two independent deadlines can be armed at
            // once, and waking at the later one would let the earlier pass
            // unnoticed until some other event happened to arrive.
            match hide_deadline.into_iter().chain(topmost_until).min() {
                Some(deadline) => ControlFlow::WaitUntil(deadline),
                None => ControlFlow::Wait,
            }
        };
    });
}

/// The window's own fill, parsed out of `color`, so the frame the page has not
/// painted yet is already the right shade — `style.css` is a separate `app://`
/// request, so there is a frame in between where a wrong fill reads as a flash.
///
/// Only `#rgb` and `#rrggbb` are understood. Anything else — `rgba(...)`, a
/// named colour — falls back to black, which is one unstyled frame rather than
/// a guess at a colour we cannot read.
fn backgroundRgba(color: &str) -> wry::RGBA {
    let hex = color.trim().strip_prefix('#').unwrap_or("");
    let digits: Vec<u8> = match hex.len() {
        // #rgb is shorthand for #rrggbb — each digit doubled, not zero-padded.
        3 => hex
            .chars()
            .filter_map(|c| c.to_digit(16))
            .map(|d| (d * 17) as u8)
            .collect(),
        6 => (0..3)
            .filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
            .collect(),
        _ => return (0, 0, 0, 255),
    };
    // A short vec means a non-hex character was dropped above.
    match digits[..] {
        [r, g, b] => (r, g, b, 255),
        _ => (0, 0, 0, 255),
    }
}

/// Everything the page needs before its own scripts run, as four globals.
///
/// Handed over this way rather than fetched: `fetch()`ing catalog.json from the
/// page would hit CORS restrictions. serde_json handles escaping, so a color or
/// a game name can hold anything without breaking out of the script.
fn initScript(base_dir: &Path, config: &Config, games: &[catalog::Game]) -> String {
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
