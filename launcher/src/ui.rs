// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 da1sh1n
// This file is part of Romzeta, licensed under the GNU General Public License
// v3.0 or later. Romzeta comes with ABSOLUTELY NO WARRANTY. See the LICENSE file
// or <https://www.gnu.org/licenses/> for details.

//! Builds the window and the webview in it, and runs the event loop. The
//! wire itself — what each IPC message means — is `ipc::handleIpc`; what the
//! page is handed at load is `page::initScript`.

// ########## WINDOW, WEBVIEW AND EVENT LOOP ##########

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Instant;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
#[cfg(not(windows))]
use tao::platform::unix::{EventLoopBuilderExtUnix, WindowExtUnix};
use tao::window::WindowBuilder;
#[cfg(not(windows))]
use wry::WebViewBuilderExtUnix;
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;
use wry::{WebContext, WebViewBuilder};

use crate::catalog;
use crate::constants::*;
use crate::ipc::Action;
#[cfg(windows)]
use crate::tray;
use crate::window;
use crate::{assets, config, game_output, ipc, keeper, launch, order, page};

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

/// The event loop's own mutable state. Collapsed from four independent
/// locals into one struct the loop owns, so what the loop is tracking is
/// declared in one place rather than four.
struct LoopState {
    /// Set once a game is confirmed up: the page is playing its outro and will
    /// ask to go, and this is the deadline by which we go regardless.
    hide_deadline: Option<Instant>,
    /// Raised by whichever of those two arrives first, and lowered again at the
    /// end of the pass that acts on it — the launcher can be brought back from
    /// the taskbar and start a second game.
    hiding: bool,
    /// Latches on the first request to quit. Control flow is decided at the end
    /// of every pass, and tao keeps delivering events (window teardown, redraw
    /// bookkeeping) after Exit is asked for — without this latch one of those
    /// passes overwrites Exit with Wait, and the launcher lives on as a
    /// process with no window, still holding the single-instance mutex.
    exiting: bool,
    /// The end of the grace period `window::raise` opened. Cleared once it has
    /// been acted on, so the drop happens exactly once.
    topmost_until: Option<Instant>,
}

impl LoopState {
    fn new() -> Self {
        Self {
            hide_deadline: None,
            hiding: false,
            exiting: false,
            topmost_until: Some(Instant::now() + TOPMOST_GRACE),
        }
    }
}

/// Opens the launcher window and runs until it closes.
pub fn run(base_dir: &Path) -> wry::Result<()> {
    let config = config::load(base_dir);
    let games = catalog::load(base_dir);
    let init_script = page::initScript(base_dir, &config, &games);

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

    let mut event_loop_builder = EventLoopBuilder::<UserEvent>::with_user_event();
    // The Wayland app_id, which Hyprland window rules match to float and center it
    #[cfg(not(windows))]
    event_loop_builder.with_app_id(APP_ID);
    let event_loop = event_loop_builder.build();
    let proxy = event_loop.create_proxy();
    #[cfg(not(windows))]
    let restore_proxy = proxy.clone();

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
    #[cfg(windows)]
    if !tray::init(proxy.clone()) {
        game_output::Log::open(base_dir)
            .line("failed to create the tray icon window; continuing without one");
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

    let builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_custom_protocol("app".into(), move |_webview_id, request| {
            assets::handleRequest(&base_for_protocol, request)
        })
        .with_url("app://localhost")
        .with_initialization_script(init_script)
        .with_background_color(backgroundRgba(&config.primary_color))
        .with_ipc_handler(move |request| {
            match ipc::handleIpc(request.body().as_str()) {
                Action::Close => {
                    let _ = proxy.send_event(UserEvent::CloseRequested);
                }
                Action::Hide => {
                    let _ = proxy.send_event(UserEvent::HideRequested);
                }
                // The order control. Checked against the known names rather
                // than stored as given: a mode this launcher doesn't know is
                // a bug on the page's side, and writing it down would turn
                // one bad message into a config that reads wrong forever.
                Action::Mode(mode) => {
                    if order::isMode(&mode) {
                        config::store(&base_for_settings, "order_mode", mode.into());
                    }
                }
                // A drag in arrange mode, as the ids in their new left-to-right
                // order. Normalized before storing, so whatever the page sent
                // is written down as a complete, duplicate-free permutation —
                // the file never holds a list a later run has to repair.
                Action::Order(sent) => {
                    let normalized = order::normalize(&sent, game_count);
                    config::store(&base_for_settings, "user_order", config::ids(&normalized));
                }
                Action::Launch(index) => {
                    let Some(game) = games.get(index) else {
                        return;
                    };

                    // The whole launch goes to a worker thread, which reports
                    // back through the same proxy the close button uses. Not
                    // one step of it may happen here: a game flagged `steam`
                    // waits up to STEAM_WAIT for the client before anything is
                    // even spawned, and blocking the UI thread would freeze
                    // the very animation that exists to show the player
                    // something is happening.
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
                }
                Action::Unknown => {}
            }
        });

    #[cfg(windows)]
    let webview = builder
        .with_additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
             --disable-gpu --disable-extensions --disable-background-networking \
             --disable-backgrounding-occluded-windows --disable-breakpad \
             --disable-component-update --disable-default-apps --disable-sync \
             --no-default-browser-check --renderer-process-limit=1",
        )
        .build(&window)?;
    // `build` is X11-only on Linux; the GTK box works on Wayland too
    #[cfg(not(windows))]
    let webview = builder.build_gtk(window.default_vbox().expect("tao window has no GTK box"))?;

    let mut state = LoopState::new();

    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(UserEvent::CloseRequested) => {
                state.exiting = true;
                #[cfg(windows)]
                tray::remove();
            }
            Event::UserEvent(UserEvent::HideRequested) => state.hiding = true,
            Event::UserEvent(UserEvent::TrayRestoreRequested) => {
                window.set_visible(true);
                window::raise(&window);
                state.topmost_until = Some(Instant::now() + TOPMOST_GRACE);
                #[cfg(windows)]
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
                    if let Some(pid) = pid
                        && pid > 0
                        && let Err(error) = keeper::spawn(&base_for_usage, pid, playtime.as_deref())
                    {
                        game_output::Log::open(&base_for_usage).line(&format!(
                            "failed to start detached keeper for pid {pid}: {error}"
                        ));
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
                    state.hide_deadline = Some(Instant::now() + LAUNCH_HIDE_FALLBACK);
                    // No tray on Linux: the window comes back on its own once the game is gone
                    #[cfg(not(windows))]
                    if let Some(pid) = pid {
                        let proxy = restore_proxy.clone();
                        thread::spawn(move || {
                            while common::lease::processExists(pid) {
                                thread::sleep(RESTORE_POLL);
                            }
                            let _ = proxy.send_event(UserEvent::TrayRestoreRequested);
                        });
                    }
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
        if let Some(deadline) = state.hide_deadline
            && Instant::now() >= deadline
        {
            state.hiding = true;
        }
        if let Some(deadline) = state.topmost_until
            && Instant::now() >= deadline
        {
            window::dropTopmost(&window);
            state.topmost_until = None;
        }
        if state.hiding {
            state.hiding = false;
            // Disarmed here rather than left to expire, so the page's request
            // and the backstop can't minimize the same launch twice.
            state.hide_deadline = None;
            state.topmost_until = None;
            window::hide(&window);
            #[cfg(windows)]
            if !tray::show() {
                game_output::Log::open(&base_for_usage)
                    .line("failed to add the tray icon; continuing without one");
            }
            // Off screen is the only moment the outro can be torn down without
            // being seen unwinding.
            let _ = webview.evaluate_script("window.__launchReset && window.__launchReset();");
        }
        *control_flow = if state.exiting {
            ControlFlow::Exit
        } else {
            // Whichever is sooner: two independent deadlines can be armed at
            // once, and waking at the later one would let the earlier pass
            // unnoticed until some other event happened to arrive.
            match state
                .hide_deadline
                .into_iter()
                .chain(state.topmost_until)
                .min()
            {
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
