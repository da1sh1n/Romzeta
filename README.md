# Romzeta

> ## ⚠️ Status: vibecoded
>
> **Every line of this project so far is vibecoded.** It was written fast, with an LLM,
> to get the shape of the thing working — not carefully, not to any standard, and not
> reviewed line by line.
>
> It runs, but treat it accordingly: assume bugs, assume rough edges, assume things that
> only work because nothing has poked at them yet.
>
> I intend to go over the whole codebase myself later — read it end to end, clean it up,
> refactor it into my own style, and check that it is actually correct as far as I know
> how. Until that pass is done, this disclaimer stands.

**Game cartridge system.** — turn any storage device into a game cartridge that
*just works* when you plug it in.

*Romzeta* — **ROM** + *-zeta*, from the Slovak *kazeta*, "cartridge".

Romzeta is made of three apps:

- **Launcher** — lives *on the cartridge*. A clean, full-screen wall of cover art;
  click a cover to launch the game.
- **Listener** — lives *on your PC*. When you plug in a Romzeta cartridge, it recognizes
  it and starts that cartridge's launcher automatically — like slotting a cartridge into
  a console. On Windows that's a small background app; on Linux nothing runs at all until
  you plug something in. *(Windows build works; Linux not started.)*
- **Installer** — the one file you download. It turns blank media into a cartridge,
  installs the listener, and edits cartridges you already made. Everything else is carried
  inside it: no downloads, no prerequisites. *(Built and tried on real media.)*

A fourth binary, **keeper**, ships on the cartridge beside the launcher but is not an app you
open. The launcher starts one when a game starts, and it keeps the cartridge from going idle
under a running game, records that game's playtime, and tells the listener a game is up.

All three build and run on Windows. The manual setup below still works and is documented as
the alternative to the installer.

> Developers: each app documents itself — [launcher/structure.md](launcher/structure.md)
> (cartridge side), [listener/structure.md](listener/structure.md) (PC side), and
> [installer/structure.md](installer/structure.md) (setup-side spec).

---

## Working tree

```text
Romzeta/
  launcher/          The cartridge-side app (Rust + webview)
    src/             App code, the UI, and the seed data files
      main.rs          Entry point; one file per job beside it (ui, launch,
                       config, catalog, assets, window, log, constants,
                       content, instance, keeper, steam, order, tray, …)
      ui/              The web half, baked into the exe at build time:
        index.html     The UI's markup
        style.css      Its look
        app.js         Its behaviour — an ES module importing nine more
      catalog.json     Seed game list — name, exe path, cover image
      config.toml      Seed look & feel
    assets/
      fonts/
        DepartureMono.woff2  The typeface, also baked into the exe
    licenses/        Third-party licences the launcher's assets ship under:
      OFL-DepartureMono.txt  Departure Mono, by Helena Zhang,
                             SIL Open Font License 1.1
    structure.md     Developer reference for the cartridge side
    TODO.md          What's left to build on the cartridge side
  listener/          The PC-side app (Windows built, Linux not started)
    src/
      main.rs        Entry point, --check and --signature handling
      volume.rs      The shared core: verify, then launch
      trust.rs       Which file to check, holding it still, and saying why not
      version.rs     x.y.z — its own, and a launcher's per its signature
      constants.rs   Every constant the crate owns, in one file
      alert.rs       The one thing it ever says out loud
      log.rs         The activity log
      trigger/       The only per-OS part
        windows.rs   Resident: hidden window + WM_DEVICECHANGE
        linux.rs     One-shot udev handoff — placeholder, not built
    build.rs         Bakes keys/*.pub in as the keys it trusts
    README.md        What the listener is, in short
    structure.md     Spec for the PC-side listener — including the two
                     execution models (resident on Windows, one-shot on Linux)
    TODO.md          Build order for the listener
  installer/         The setup app (Rust + egui) — one self-contained exe
    build.rs         Stages the payload; fails the build if it's missing
    src/
      main.rs        Entry point; lib.rs is the module map
      app.rs         Wizard state and the create-vs-edit routing rule
      ui/            The screens; ui/mod.rs is the shell and the footer,
                     games.rs the per-game ones, listener.rs the PC-side one
      payload.rs     The embedded launcher, keeper, listener and seed files
      cartridge.rs   The write: copy, catalog, config, launcher
      listener.rs    Job 2 — install folder, Run entry, uninstall
      detect.rs      Finding a game's exe, and measuring the folder
      volume.rs      Which drives can be cartridges, and which already are
                     (by verifying the launcher, never by running it)
      copy.rs        The cancellable, measured file copy
      shell.rs       The window, the event loop, and the clipboard
      catalog.rs / image.rs / version.rs / work.rs / constants.rs
      autoplay.rs / clipboard.rs / font.rs / steam.rs / wake.rs
    structure.md     Reference for the setup side
    TODO.md          What's left — chiefly a run on real media
  keeper/            The keepalive worker that ships beside the launcher
    build.rs         Embeds the version info Task Manager shows
    src/
      main.rs        Entry point: --pid, --base, --playtime
      run.rs         The loop: touch the disk, tick playtime, hold the lease
      playtime.rs    The per-game counter
      window.rs      A hidden window, purely to carry the AUMID identity
      constants.rs   Every constant the crate owns, in one file
    TODO.md          The stats plan
  common/            Log plumbing, UTC dates, UTF-16, the registry, the active-game
                     lease, the AppUserModelID that groups all four under one
                     Task Manager entry, and the x.y.z contract — shared by every
                     program here
  trust/             Verifying a signature and reading the role out of it
  sigblock/          The appended ROMZETASIG footer: attach, read, strip
  xtask/             The build tool: release, sign, verify, keygen, version, test
  hardware/          The cartridge enclosure — FreeCAD model and notes
  keys/              Trust anchors compiled into the listener at build time
  Cargo.toml         Workspace tying every crate above together
  SIGNING.md         The signing scheme, the roles, and the build order
  CLAUDE.md          Repository rules for LLM-assisted work
  README.md          This file
  LICENSE            PolyForm Noncommercial 1.0.0
```

---

## Install

### The launcher (cartridge)

1. **Build it**:
   ```sh
   cargo run -p xtask -- release
   ```
   Running `launcher.exe` once creates its content folders beside itself and seeds
   `config.toml` + `catalog.json` if missing.

2. **Add your games** — beside `launcher.exe`:
   - Put each game's install under `games/…`.
   - Put each cover image (600×900, 2:3) under `assets/images/…`.
   - List them in `catalog.json`:
     ```json
     [
       { "name": "Elden Ring", "exe": "games/elden_ring/elden_ring.exe", "image": "assets/images/elden_ring.png", "steam": true }
     ]
     ```
     Paths are relative to `launcher.exe`'s own folder. `steam` is optional and defaults to
     false — set it for a game whose DRM refuses to start unless the Steam client is up, and
     the launcher brings Steam up silently first. Your edits here are **never overwritten**
     by a rebuild.

3. **Ship it** — copy `launcher.exe` and its content folder onto the cartridge (any storage
   device: NVMe, SSD, HDD, USB). They travel together.

### The listener (PC) — *Windows works, Linux not started*

Auto-starts a cartridge's launcher when you plug it in. Windows and Linux, built from one
codebase but working quite differently: on Windows it's a small app running quietly in the
background, on Linux it isn't running at all until the system wakes it on connect.

Until the installer ships, setting it up is manual:

1. `cargo run -p xtask -- keygen` — once, if you have never built this tree. It writes
   `keys/dev.pub`, which the listener compiles in as a key it trusts. Without it the listener
   does not build at all: a listener with nothing to trust would accept nothing.
2. `cargo run -p xtask -- release` — builds the launcher and the listener and **signs** them.
   The signature is what makes a drive a cartridge, so an unsigned launcher is ignored.
3. `target\release\listener.exe --check .` — runs the core once by hand, to confirm it
   works before relying on it.
4. Copy the signed `launcher.exe` to the root of the drive, with its `catalog.json`,
   `config.toml`, `games/` and `assets/images/` beside it.
5. Run `listener.exe` from wherever you placed it. It stays in the background — no window,
   just a tray icon whose menu is *Open log* and *Exit* — and starts the launcher when you
   plug the cartridge in. `listener.log`, right beside it, says what it did.

There is nothing to pair. The listener accepts a cartridge when the `launcher.exe` at its root
carries a signature from a key that listener was built with, and refuses everything else — so
a drive with a launcher you did not sign does nothing, and there is no list anywhere to keep
in step.

`listener.exe --check E:\` answers "would this cartridge launch?" without plugging anything
in, and `listener.exe --signature` says which keys a given copy trusts. See
[listener/README.md](listener/README.md), [listener/structure.md](listener/structure.md) and
[SIGNING.md](SIGNING.md) for the rest.

### The installer — *built and tried on real media*

The piece that makes all of the above unnecessary: one file that writes the cartridge and
sets up the listener for you. It carries the launcher, the listener and their seed files
inside itself and downloads nothing.

One command. The installer embeds the other binaries, and every shipped binary has to be
signed before it is embedded, so the order is not negotiable — `xtask` owns it:

```sh
cargo run -p xtask -- release
```

That builds and signs `launcher.exe`, `listener.exe` and `keeper.exe`, then builds the
installer around the signed launcher and listener and signs that too. Never produce a
release artifact with a bare `cargo build --release`: an unsigned launcher is not a
cartridge, and every listener will ignore it without saying why. See
[SIGNING.md](SIGNING.md) §4.

`target/release/installer.exe` then does three things:

- **Make or edit a cartridge** — pick an **external** drive (internal disks and the one
  Windows is on are not offered), choose a key, add game folders (it finds each game's exe for
  you and asks when it can't be sure), pick covers, and copy. A drive that is already a
  cartridge opens for editing instead: add games, remove games, change the key.
- **Set up this PC** — installs the listener to `%LOCALAPPDATA%\Romzeta\`, where it keeps its
  log too. There is no config file — what a listener trusts is compiled into it. Pairs it
  with your cartridge's key, starts it, and registers it to start at login. **Nothing in the
  installer asks for administrator**, this included.
- **Uninstall** — removes the folder *and* the login entry.

See [installer/structure.md](installer/structure.md) for how it decides all of that.

---

## Use

1. Plug in the cartridge. With the Windows listener running, that is all you do.
2. Otherwise run `launcher.exe` yourself.
3. The launcher opens full of cover art:
   - **Click a cover** to launch that game.
   - **Click the close button** — the last item in the toolbar across the top — to exit.
4. Once the game is up the launcher **hides itself to a tray icon** rather than exiting.
   Click the icon to bring it back and start something else.
5. Tweak the look by editing `config.toml` — the three-colour palette, spacing, corner
   rounding, card shadow, the moving background (`particles`, `fog` or `simple`), the
   cursor ring, how far unselected covers fade, and whether the selected game's name shows
   under the row. Blank or invalid values fall back to sensible defaults.

---

## License

[PolyForm Noncommercial 1.0.0](LICENSE) © 2026 da1sh1n. Use, study, modify and share it
for any noncommercial purpose. Selling it, or using it in a paid product or service, needs
separate permission from the author.

The license covers everything in this repository, in every folder: code, build scripts,
docs and the `hardware/` models. The exceptions are third-party files, which keep their own
terms:

- `launcher/assets/fonts/DepartureMono.woff2` — SIL Open Font License 1.1, see
  `launcher/licenses/OFL-DepartureMono.txt`
- `hardware/PH80-583S.step` — the NVMe adapter board, its maker's model
