# Romzeta Keeper — TODO

## Stats plan

- [ ] Split the live per-run counter from the persisted aggregate stats.
- [ ] Keep the active session in `counter.txt` and refresh it on each keepalive tick.
- [ ] Persist aggregate values in `stats.toml` with:
  - `playtime_seconds`
  - `last_played`
  - `played_count`
- [ ] On session end, add the live counter to `playtime_seconds`, update `last_played` to the current Unix timestamp, increment `played_count`, and reset `counter.txt`.
- [x] Preserve the current `--playtime` override for custom file paths. `PLAYTIME_FLAG` and
      `KeeperArgs.playtime_path` in [`../common/src/cartridge.rs`](../common/src/cartridge.rs)
      carry it; [`src/main.rs`](src/main.rs) hands it to `run`.
- [ ] Default to the cartridge root when the flag is absent. `keepAlive`
      ([`src/run.rs`](src/run.rs)) still falls back to listing the root instead.
- [ ] Decide whether `stats.toml` is created lazily on first run or at install time.
- [ ] Add `first_played`, set once and never rewritten. The launcher's stats card shows it — see
      [`../launcher/TODO.md`](../launcher/TODO.md#stats-card--right-click).

- [ ] Add `seeded_playtime_seconds`, written once by the installer from Steam's own record and never
      re-read. Kept apart from `playtime_seconds` so the card can say "122h on Steam + 1h here" and
      so re-running the installer over a cartridge cannot double-count. See
      [`../installer/TODO.md`](../installer/TODO.md#starting-from-steam-progress).

## Achievements

With no Steam client running, `SteamAPI_Init` fails and an unlock happens nowhere. A `steam_api`
shim beside the game answers `SetAchievement` and `StoreStats` itself, so while the game is running
the cartridge is the only record — Steam is not asked, and does not have to exist. Asking it comes
later and on purpose, from [Sync to Steam](#sync-to-steam) below.

The store is the `[achievements]` block in `stats.toml`, not a file of its own. It sits beside the
`counter.txt` the launcher already points this binary at, so one path serves both.

- [ ] The `steam_api` shim beside the game — answer the stats calls locally instead of failing.
- [ ] Record each unlock as an achievement id and a Unix timestamp.
- [ ] **Rename the game's original DLL, never overwrite it**: `steam_api64.dll` becomes
      `steam_api64.romzeta-orig.dll` and the shim takes its place. The sync loads that file, so
      without this rule the whole second half is impossible. Never ship Valve's redistributable on
      the cartridge — the game's own copy is already there, and loading it at runtime keeps a
      proprietary DLL out of what Romzeta distributes.
- [ ] `source` in the store — `steam`, `galaxy`, `eos` or `none`, from the catalog. A Galaxy or EOS
      shim later is then a new marker rather than a store migration.

## Sync to Steam

Steam is where achievements are stored *publicly*. A cartridge that captures unlocks and never
pushes them leaves the profile wrong forever, and one that starts empty tells the player they have
unlocked nothing in a game they have played for years. So: both directions, as a union — an
achievement never un-unlocks, which makes the merge trivial.

Keeper is the binary because keeper owns the store, and because one process per app id is not a
choice: `SteamAPI_Init` binds a process to exactly one app. `--sync` is a mode that returns before
`window::runBehindHiddenWindow`, spawned once per game by the launcher's button
([`../launcher/TODO.md`](../launcher/TODO.md#sync-button)).

**No Steam Web API.** No key to paste, no network, no public-profile requirement. Everything is read
live through the game's own `steam_api` DLL.

- [ ] `--sync`, with `--base`, `--exe` and `--store`, plus `--pull-only` for the installer's seed.
- [ ] `src/steam_api.rs` — the dynamic binding.
- [ ] `src/sync.rs` — the sequence below, the merge, and the write.
- [ ] `common/src/stats.rs` — the store parser, shared with the launcher's card.
- [ ] `common/src/steam.rs` — a **new** module, so this binary can reach what the other two
      already know. Nothing is being de-duplicated: the two existing `steam.rs` files share no
      function and no constant. From [`../installer/src/steam.rs`](../installer/src/steam.rs):
      `APPID_FILE` and `parse` (the app-id reader, not `parseAppid` — that name does not exist).
      From [`../launcher/src/steam.rs`](../launcher/src/steam.rs): the `InstallPath` lookup
      inside `steamExe`, and the `ActiveUser` read inside `isReady`, neither of which is a
      function today. The keeper has no Steam code at all yet.

### The store

```toml
playtime_seconds = 3612
seeded_playtime_seconds = 122400
last_played = 1756684800
played_count = 7

# id = unix seconds. The union of what the shim recorded and what Steam had.
[achievements]
"ACH_WIN_ONE_GAME" = 1756684123

# id = unix seconds Steam confirmed it. Absent = still only on the cartridge.
# Never written for a galaxy or eos game.
[pushed]
"ACH_WIN_ONE_GAME" = 1756690000
```

Flat tables of quoted-key/integer pairs, parsed by hand in the shape of `common/src/lease.rs`'s
plain `key=value` file. **No new dependency:** this crate has no TOML crate today, and the file is
machine-owned — nobody hand-edits it.

### The Steam-side write

`LoadLibraryW` plus `GetProcAddress`, both already available under the
`Win32_System_LibraryLoader` feature this crate links for `GetModuleHandleW`. No new crate, no
Steamworks SDK, no build-time linkage.

1. `LoadLibraryW` the absolute path to `steam_api64.romzeta-orig.dll` beside the exe. Nothing there
   is the answer "this game has no Steam library to sync through". Never fall back to the shim.
2. Set `SteamAppId` and `SteamGameId` from `steam_appid.txt`, and the working directory to the exe's
   folder. `steam_api` reads all three and which one it prefers varies by SDK version.
3. `SteamAPI_InitFlat`, falling back to `SteamAPI_Init`. A failure here is the honest answer for
   "Steam is not running" and "not signed in" — report it, do not diagnose further.
4. **The licence check, before anything is written.** `SteamAPI_ISteamApps_BIsSubscribedApp`; false
   stops the run with "this Steam account does not own *name*" and changes nothing. A family-shared
   game returns true while the borrow is active, which is the behaviour we want;
   `BIsSubscribedFromFamilySharing` separates the two for the wording only.
5. `SteamAPI_GetHSteamUser`, then `SteamInternal_FindOrCreateUserInterface` against
   `STEAMUSERSTATS_INTERFACE_VERSION013`, `012` and `011` in turn.
6. `RequestCurrentStats`, then pump `SteamAPI_RunCallbacks` until `GetNumAchievements` answers
   non-zero or the wait runs out. Stats arrive asynchronously; there is nothing to read before they do.
7. **Pull** — `GetAchievementName(i)` and `GetAchievement` across all of them. Every unlocked one
   goes into `[achievements]` and `[pushed]` at once, because Steam already has it.
8. **Push** — `SetAchievement` for each id in `[achievements]` Steam reports locked, then one
   `StoreStats` for the lot, pumped until it lands. Record `[pushed]` only for the ids Steam then
   reports unlocked: a failed `StoreStats` must leave that table untouched so the next sync retries.
9. `SteamAPI_Shutdown`, write the merged store, exit `0` on success.

A DLL missing the `SteamAPI_ISteamUserStats_*` flat exports is too old to sync through. Say so and
skip it — do not reach for the C++ vtable, because the index is not a contract.

### What it cannot do

The launcher's card has to say all three; a player who finds out afterwards will read it as a bug.

- **Unlock times are not carried over.** Steam stamps a pushed achievement "now" and offers no way
  to backdate one. Pulled achievements carry no readable time either, so they take the sync's own.
  The cartridge keeps the real times; the profile shows the sync.
- **Steam counts the sync as playing the game.** `SteamAPI_Init` registers the process as that app,
  so the profile briefly says "Playing *name*" and a minute or two lands on it.
- **Cartridge playtime can never be pushed.** Steam counts only time it observed itself.
