# Romzeta Installer — TODO

The installer specced in [`structure.md`](structure.md) is **built** and has been exercised end
to end on real media. What is left is the Linux target.

## Future

- [ ] Theme screen: edit the launcher's `config.toml` from the wizard, with a live preview.
- [ ] Launch options per game, in Steam's syntax — extra arguments and `%command%`.
- [ ] Transfer speed on the working screen. The time-left half is built — see below.
- [ ] A button that checks GitHub releases for a newer installer, and the releases to check against.
- [ ] Detect whether a game can track achievements when it is added, and record it in the catalog.
- [ ] Linux target: `/opt` or `~/.local/share` instead of Program Files, a **udev rule**
      instead of a Run key (not a systemd user service — nothing runs between connections),
      Linux launcher binary instead of `launcher.exe`. `volume.rs` and `listener.rs` are the
      two modules with `#[cfg(windows)]` platform halves; everything else is portable
      already.

### Theme screen

A wizard screen with one control per key in [`../launcher/src/config.toml`](../launcher/src/config.toml)
— color pickers for the `*_color` keys, sliders for the gaps, sizes, radii and the `0..1` values,
checkboxes for `show_captions` and `show_console_window`, dropdowns for `background_effect` and
`order_mode`. `usage_order` and `user_order` are not the user's to set here; they stay out.

Beside the controls, a preview drawn in **egui** — no webview, and no second copy of the launcher's
renderer. A still mock of a launcher row is enough: three cover plates with their shadows, opacity
and corner radius, one of them selected and captioned, the cursor ring, the toolbar text, a loading
line, an error border, a dimmed missing-game plate. It reads the same values the launcher does, so
the point is that a number moves and the picture moves with it — not pixel fidelity.

**`background_effect` is not previewed.** Particles and fog are animated, and reproducing them here
means writing them twice. The dropdown sets the key; the preview paints `primary_color` flat behind
the covers and says the effect is not shown.

Writing it: [`src/cartridge.rs`](src/cartridge.rs) currently copies `constants::LAUNCHER_CONFIG`
verbatim and only when the file is absent, deliberately — the config belongs to whoever owns the
cartridge. This screen has to serialize the edited values instead, keep the comments in the shipped
file, and still refuse to clobber an existing `config.toml` without the user saying so. Editing an
already-written cartridge means reading its config back in first.

### Launch options per game

A text field beside each game on the games screen ([`src/ui/games.rs`](src/ui/games.rs)), holding
what Steam calls launch options, and behaving the way Steam's does so nobody has to learn a second
syntax:

- Plain text is split into arguments — whitespace-separated, quotes respected — and appended to the
  game's own command line. No shell: nothing expands `*`, `&&` or `%VAR%`.
- `%command%` anywhere in the string is replaced by the game's exe. What sits before it becomes the
  program actually run, with the exe as its argument; what sits after is passed to the game. That is
  the whole point of the token — it is how a wrapper gets in front of a game.
- Steam's Linux-only `VAR=value %command%` prefix form is not supported. Say so in the field's hint
  rather than accepting it and dropping it.

Stored as an optional `args` string on `Entry` in
[`../common/src/cartridge.rs`](../common/src/cartridge.rs), written only when it is non-empty so an
untouched cartridge's `catalog.json` is unchanged. `Entry` is shared by both crates now, so the
field lands on the launcher's side in the same edit.

The launcher half is the real work: [`../launcher/src/launch.rs`](../launcher/src/launch.rs) builds
`Command::new(&exe)` with no arguments at all today. It has to parse the string, and — because
`catalog.json` is untrusted input there — run the wrapper named before `%command%` through the same
`isContained` check the exe already gets. Without that, one edited catalog line runs any program on
the machine. Not listed in [`../launcher/TODO.md`](../launcher/TODO.md) yet.

### Transfer speed and time left

**Time left is done.** `estimateEta` in [`src/work.rs`](src/work.rs) smooths the rate with an
exponential moving average (`ETA_SMOOTHING`) and shows nothing until `ETA_WARMUP` and
`ETA_MIN_FRACTION` are both past, so the figure never swings at the start. `Job.eta` carries it and
`etaText` formats it. `poll` drains once per frame, not once per chunk.

**Bytes per second is not.** Add it beside the estimate, off the same smoothed rate.

`Progress` in [`src/cartridge.rs`](src/cartridge.rs) carries `done`, `moved` and `total` — the rate
must come from `moved`, never `done`. A resumed transfer counts skipped bytes into `done` without
writing them, and reading fifty gigabytes off a drive that has written nothing would report an
absurd speed. Note there are two unrelated `Progress` types now: this one, and the resume ledger's
in [`src/progress.rs`](src/progress.rs).

## Updates from GitHub releases

`updateLauncher` and `updateKeeper` in [`src/jobs.rs`](src/jobs.rs) refresh a cartridge from the
binaries embedded here. What is missing is upstream: knowing a newer installer exists. This is the
only place the installer touches the network, and only on the button.

- [ ] Publish signed releases. `cargo run -p xtask -- release` already builds and signs; what is
      left is tagging and uploading the artifacts.
- [ ] A "Check for updates" button beside the existing two in [`src/ui/games.rs`](src/ui/games.rs).
- [ ] Compare the latest tag against [`src/version.rs`](src/version.rs).
- [ ] Verify a download against the release public key before offering to run it — the check
      `xtask verify` does. An unsigned one is not offered. Note `keys/` holds only `dev.pub`
      today; the release key has to exist before this can be built.
- [ ] Decide whether it replaces itself or just opens the release page.

## Achievements

An achievement is capturable only where the game hands it to a **library**, because a library is a
DLL beside the exe and a DLL beside the exe can be shimmed. That is the whole detection rule, and it
is why the marker list below is filenames rather than libraries. A GOG or itch build is very often a
Steam build with the DRM stripped, so the first marker catches far more DRM-free games than its name
suggests.

| `source` | Marker beside the exe | Capture | Push | Shim cost |
| --- | --- | --- | --- | --- |
| `steam` | `steam_api64.dll`, `steam_api.dll` | yes | **yes** | first |
| `galaxy` | `Galaxy64.dll`, `Galaxy.dll`, `GalaxyCSharpGlue.dll` | later | never | small — one `IStats` |
| `eos` | `EOSSDK-Win64-Shipping.dll`, `EOSSDK-Win32-Shipping.dll` | later | never | large — a wide C API |
| `none` | nothing in the list | **no** | no | — |

Push is Steam-only and stays that way. Galaxy and EOS both authenticate with a per-game client id
and secret compiled into the game's own binary, which we have no way to obtain — a wall, not a
missing feature.

A game that draws its own achievement popup and keeps the result in its own save file exposes
nothing to hook: no API, no DLL, no convention, and no Ludusavi-equivalent database of achievement
locations to embed the way the saves plan embeds one. Report `none` and say so. An honest "nothing
can read this" beats a card that shows zero unlocked forever.

- [ ] A marker list in [`src/constants.rs`](src/constants.rs), the four rows above. Filenames, not
      libraries — a new marker is a line in the list.
- [ ] Look for one beside the exe during `detect::scan` in [`src/detect.rs`](src/detect.rs).
- [ ] `source` and `tracks_achievements` on `Entry` in
      [`../common/src/cartridge.rs`](../common/src/cartridge.rs), written from that check.
      `#[serde(default, skip_serializing_if = ...)]`, the shape `steam` already uses. `Entry` moved
      to `common` behind the `catalog` feature, so this is a `common` edit that both crates see.
- [ ] **"Track achievements on the cartridge"** in [`src/ui/games.rs`](src/ui/games.rs) — pre-ticked
      when a marker matched, unticked and disabled when none did, with the detected source named
      underneath so the player knows why. *A checkbox, superseding the label this section used to
      ask for: a label cannot be turned off, and replacing a game's DLL is invasive enough that it
      should be refusable.*
- [ ] "This game keeps its achievements to itself — nothing can read them." for a `none`.
- [ ] **"Start from my Steam progress"**, offered only when the box above is ticked, `source` is
      `steam`, and an app id is known. See below.

### Starting from Steam progress

A cartridge that starts empty tells the player they have unlocked nothing in a game they have played
for years. This seeds it from what this PC already knows — and it is the one place the installer
reads the player's Steam account rather than the game's files.

**Achievements: no Web API, no key, no network.** After the game is copied, `steam_appid.txt` is
written ([`src/steam.rs`](src/steam.rs)) and the shim is installed, run the cartridge's own
`keeper.exe --sync --pull-only` once for that game. The store is empty, so nothing is pushed and the
pull fills it from the live client — the same code path as the launcher's button, not a second
implementation. Steam not running is a plain line in the summary, not a failed write.

**Playtime is not in that API at all.** It is on disk, in
`<steam>/userdata/<accountid>/config/localconfig.vdf` under
`Software / Valve / Steam / apps / <appid> / Playtime`, in **minutes**.
[`src/steam.rs`](src/steam.rs) already holds the KeyValues line reader this needs — the one
`manifest` and `quotedPair` serve for `.acf` files. `<steam>` and `<accountid>` are meant to come
from `common::steam`, which does not exist yet — see
[`../keeper/TODO.md`](../keeper/TODO.md#sync-to-steam). `ActiveUser` under Steam's `ActiveProcess`
key *is* the 32-bit account id, which is the folder name, and the launcher already reads it
inline in [`../launcher/src/steam.rs`](../launcher/src/steam.rs).

- [ ] Run the seed sync per game, after the copy and the shim, inside the existing work/progress
      reporting rather than beside it.
- [ ] `seedPlaytime` in [`src/steam.rs`](src/steam.rs) — the `localconfig.vdf` read.
- [ ] Write `seeded_playtime_seconds`, once. Never re-read it when editing an existing cartridge, or
      a second pass double-counts.
- [ ] The three limits below as UI copy on the checkbox, not only in this file.

### What sync cannot do — say it on the screen

- **Unlock times are not carried over.** Steam stamps a pushed achievement "now" and offers no way
  to backdate one; a pulled one carries no readable time either. The cartridge keeps the real times.
- **Steam counts a sync as playing the game** — the profile briefly says "Playing *name*" and a
  minute or two lands on it.
- **Cartridge playtime can never be pushed back.** Steam counts only time it observed itself, so the
  seed is a one-way snapshot for display.

## Saves system — parked until `2.x.y`

The cartridge is growing a `save/<game_id>/<profile>/` tree, and the installer is the piece that knows
*where* each game keeps its saves. It embeds the Ludusavi manifest (MIT, compiled from
PCGamingWiki — file paths and registry keys for over ten thousand games), matches the games being
written to a cartridge, and records the answer in `catalog.json`. After that the launcher never
needs the network, or the full database, or any of this machinery.

It also owns the one user-facing decision in the whole feature: whether to allow the invasive tier.

The five layers and what they each catch are described in
[`../launcher/TODO.md`](../launcher/TODO.md).

**Why `2.x.y`:** the launcher and listener grow a shared IPC protocol, and the listener refuses to
run a launcher whose `x` differs. See `project_version` in the workspace `Cargo.toml`.

- [ ] 1. An `xtask` subcommand to fetch, trim and compress the Ludusavi manifest. **The name
         `manifest` is taken** — `xtask/src/manifest.rs` is the Cargo/version-contract reader.
         Pick another before building this.
- [ ] 2. Embed it, match each game, write the `save` blocks into `catalog.json`.
- [ ] 3. `save/` in the cartridge layout, and the signed `hook.dll` beside the launcher.
- [ ] 4. The deep-mode checkbox, and the autostart branch behind it.

### 1. The Ludusavi manifest subcommand

`cargo run -p xtask -- manifest`: fetch the upstream manifest, keep `files`, `registry` and
`installDir`, and write it back out as gzipped JSON for the installer to embed. It is 16.7 MB raw
and 2.27 MB gzipped; trimmed it should land around 1–2 MB.

Keep the **Linux** entries as well as the Windows ones, with their `when` conditions intact. Linux
is on the roadmap for both other programs, the `<xdgData>` and `<xdgConfig>` paths cost very little
now, and dropping them means an installer data-format migration later instead.

Cache on the ETag: store what came back, send `If-None-Match`, rewrite only on a `200`.

Parsing is YAML, which is exactly why this lives in xtask — `serde_yaml` never ends up inside a
shipped binary. It needs `serde_yaml` here and `flate2` for the compression, both subject to
approval before they are added. If xtask has no HTTP client to reuse, taking an already-downloaded
path as an argument is a fine first version and costs no dependency at all.

### 2. Embed, match, write

`include_bytes!` the gzipped manifest and gunzip it at run time.

Match each detected game by install-directory name first — that is what the manifest's `installDir`
exists for — then fall back to a fuzzy title match. Write the resolved `save` block into
`catalog.json` alongside the fields already written in [`src/catalog.rs`](src/catalog.rs). Field
names and types match the launcher's `Game` exactly, the same hard contract the existing fields are
under.

A game that matches nothing gets no `save` block, and layer 3 picks it up at run time. That is the
designed outcome, not a failure to report.

Document the hand-edit path in [`structure.md`](structure.md): someone with a game too obscure for
the manifest should be able to write the block themselves.

### 3. `save/` and `hook.dll`

The layout writer in [`src/cartridge.rs`](src/cartridge.rs) gains `save/`. Copy the signed
`hook.dll` to the cartridge root beside `launcher.exe`.

Write `hook.dll` **always**, not only when the checkbox is ticked. Deep mode is a property of the PC
the cartridge is plugged into, not of the cartridge — the same stick may meet a machine that allows
it and one that does not.

Both [`structure.md`](structure.md) and the launcher's describe the cartridge layout and need the
same addition.

### 4. The deep-mode checkbox

A checkbox in the wizard — deep save redirection, requires elevation, **unchecked by default**.
Ticked, the listener is installed as a Scheduled Task running at logon with highest privileges
instead of the `HKCU\…\Run` key written by [`src/listener.rs`](src/listener.rs), and the choice is
recorded in listener settings. Uninstall removes the task.

This reverses a stance the project currently states outright: [`structure.md`](structure.md) has a
whole section saying nothing here elevates, and [`Cargo.toml`](Cargo.toml) carries the same line.
Both have to be rewritten to say nothing elevates *unless the user asks for it*, or the code and the
documentation will contradict each other.

The wizard has to say plainly what the checkbox buys and what it costs: saves captured for games no
other layer can reach, at the price of injecting a DLL that anti-cheat may well refuse. Someone
ticking it deserves to know both halves.
