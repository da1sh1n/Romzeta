# Romzeta — structure review and refactor

Working document for a multi-session refactor. **This file is the only thing a new session needs
to read to pick the work up.** It carries the block order, the spec for every block still to
run, the decisions already taken, the verification gate, and the progress log. A block's spec is
deleted once it lands — its progress-log row is the record from then on.

Delete it when block 21 is done.

---

## How to resume in a fresh session

1. Read this file top to bottom. Do not re-derive the findings — they are already verified
   against code.
2. Look at the **Progress log** at the bottom for the first block marked `not started`.
3. Launch **one** `sonnet` subagent for that block, using the block's spec plus the
   **Standard brief preamble** (both below).
4. When it returns, check its work against the code — not against its report. Read the diff, spot-check the changed files. **Do not re-run the verification gate** — the subagent already ran it as part of its brief; take its reported output at face value unless the diff you read looks wrong, or its report shows a failure. Re-run a gate command yourself only to chase down something that looks broken, never as a routine double-check.
5. Append one line to the progress log, quoting the subagent's gate output. Only then launch the next block.

Do not run two agents at once. Do not chain blocks without the user's go-ahead — the user is on
credits, not a usage limit.

---

## Status snapshot

| | |
|---|---|
| Blocks done | **16 of 25** — 1, 1b, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 14b, 14c. Block 15 is skipped, so 24 will ever run |
| Test total | **127 passing, 0 failing** (`cargo run -p xtask -- test`, re-run 2026-09-06 after block 14b) |
| Clippy | **0 errors, 0 warnings** — clean workspace-wide, re-confirmed 2026-09-06 |
| fmt | **clean.** The two sites written after block 14's gate — `installer/src/app.rs:233` and `installer/src/game.rs:219` — were cleared by block 14c |
| Git | nothing staged, nothing committed, no version bumped. Blocks 10-14, 14b and 14c are all uncommitted |
| Next block | **14d — the unowned files' two leftovers**, then 16. 14e is optional; 15 is skipped for want of `.ico` files |

The specs for blocks 1-14 have been deleted now that they are done. What each one changed, and
what its gate reported, is in the **Progress log** at the bottom — that is the record. The
findings those specs came from are gone too, except the four that still feed unfinished work.

---

## Context

The README says the tree was written fast with an LLM and needs a read-through. That pass is
underway: `*/human_check_todo.md` shows keeper 6/6, listener 10/12, launcher 4/31, installer
0/24, common / sigblock / trust / xtask 0.

**Evidence standard: code only.** The comments and `.md` files are AI output of the same vintage
as the code, so nothing here rests on a comment saying so. Where a comment was the only evidence
for something, the finding was dropped or re-derived from the code. Two comments were checked
against the code and found false — see §0.

**Verdict: the project structure is right.** Crate split, `default-members` forcing build order,
one file per job, one `constants.rs` per crate, `tests/` outside the crate under test, the
sign→embed order — all of it holds. Nothing here moves or renames a crate.

What is wrong: **the contracts between the four programs are each written down two or three
times.** Two files hold four jobs each. One failure path killed the launcher with no window, no
message and no log line (fixed, block 1). And three of the four binaries have no icon.

---

## Decisions already taken — do not re-litigate

| Decision | Settled as |
|---|---|
| Scope | Single-source the contracts **and** split the two big files |
| Shared home | **`common`** — no new crate |
| Timing | Refactor lands **before** the user's `human_check_todo.md` read-through |
| Execution | One subagent per block, strictly sequential, `sonnet` for every block |
| `gameDir` rule | The installer's stricter `parts.len() >= 3` wins |
| `romzetaDataDir()` | Returns `Option<PathBuf>`, **no fallback baked in** — callers keep their own policy |
| `Entry` + serde | Behind a `catalog` cargo feature so serde reaches only launcher and installer |
| Worktrees | **Never** — the user has files open in VS Code |
| Version bumps | Not part of any block. They happen when the user says "done" |
| Commits | Never implied by finishing. The user asks, explicitly, each time |

---

## §0 — The doc layer is unverified, and demonstrably wrong in places

~2,650 lines of prose (`structure.md` ×3, `TODO.md` ×4, `README.md`, `listener/README.md`,
`SIGNING.md`) plus heavy doc comments throughout, all written by the same process as the code.
**None of it is on any `human_check_todo.md` list** — those lists cover `src/` only. Neither is
any `tests/*.rs` file.

Two comments, checked against the code:

1. `listener/src/volume.rs:124-127` says `current_dir` is the volume root *"because the launcher
   resolves its content relative to where it runs"*. It does not:
   `launcher/src/content.rs:20-25` uses `env::current_exe().parent()`. Nothing reads the cwd.
   The `current_dir(root)` call is dead configuration.
2. `launcher/src/ui.rs:8` says *"the four IPC messages"*. The code below it handles five
   (`ui.rs:145-217`: `close`, `hide`, `launch:`, `mode:`, `order:`).

Neither is worth fixing individually. What matters for the read-through: **treat every comment
as a claim to check, not as evidence**, and delete rather than correct — CLAUDE.md §3 already
forbids most of what is there (the workspace `Cargo.toml` spends ~40 lines narrating build
order; `installer/Cargo.toml` ~35 on why `eframe` was dropped).

---

## The contract that now exists (built in block 2)

`common/src/cartridge.rs`, `common/src/paths.rs` and `common/src/win32.rs` are the shared home,
and the code is the reference for what they hold. Only the piece block 14b has to work inside is
kept here.

### `common/Cargo.toml`

```toml
serde = { version = "1.0.229", features = ["derive"], optional = true }

[features]
catalog = ["dep:serde"]
```

**No workspace member enables `catalog` yet**, so `Entry` is not compiled by the default build.
It goes live when blocks 3 and 4 turn the feature on from `installer/Cargo.toml` and
`launcher/Cargo.toml`.

**Verified, do not re-investigate:** `cargo tree -p listener | grep serde` is non-empty, but
those are *build*-dependency edges via `winres → toml → serde`. Runtime edges
(`cargo tree --edges normal`) are 0 for listener, keeper and default `common`, and 3 with
`--features catalog`. The gating is correct.

---

## Findings that still feed unfinished work

Severity: 🔴 blocks · 🟡 should fix · 🟢 optional.

Every other finding — Phases 1, 2a, 2b, 2d, 2e, 3, 4, 5a, 5b and 6 — has been consumed by a
landed block and is deleted. Three remain because a block still depends on them, plus the list
of things that were checked and are deliberately being left alone.

### 2c. `catalog.json` — two structs, and its path rules three times

The evidence for **block 14b**. Written before blocks 3, 4 and 14b, so the line numbers are the
old ones; the type and the filename are single-sourced now, the parse and serialize still are
not.

- `installer/src/catalog.rs:29-48` and `launcher/src/catalog.rs:32-53` each call `serde_json`
  against the same file, independently. **Still true** — this is what block 14b moves.
- Resolved by blocks 3 and 4, listed so nobody re-derives them: the two `Entry`/`Game` structs
  became one shared `Entry`; the two `gameDir()` accept-sets became the installer's stricter
  `parts.len() >= 3`; the three escape-the-root checks became `contract::isContained`; and the
  two slug rules (`_` and `-`) became `contract::slug`, so `logs/<slug>/` and `games/<slug>/`
  now match.

### Phase 4b — 🟡 Three of the four binaries have no icon

`grep set_icon */build.rs` returns exactly one hit: `listener/build.rs:88`
(`assets/listener.ico`). Consequences, in code:

- `launcher/src/tray.rs:177` loads `LoadIconW(ptr::null_mut(), IDI_APPLICATION)` — the generic
  Windows default. The launcher's tray icon is the blank app icon, next to the listener's real
  one.
- `launcher.exe`, `keeper.exe` and `installer.exe` carry no icon resource, so Explorer, the
  taskbar and the download folder show them with the default PE icon. The installer is the one
  file a user downloads.

### Things that look like findings and are not (checked in code)

- `installer/src/constants.rs:126` `STALE_CONFIG_FILE` has the same **value** as `CONFIG_FILE`
  four lines up, but `installer/src/listener.rs:119` joins it to the **listener's install dir**,
  while `CONFIG_FILE` names the **cartridge's** launcher config. Two different files that share
  a filename. **Do not collapse them.** Renaming it `LEGACY_LISTENER_CONFIG` is optional.
- `installer/src/steam.rs` vs `launcher/src/steam.rs` — same filename, no shared function or
  constant. The installer parses `appmanifest_*.acf` at add time; the launcher polls
  `HKCU\…\ActiveProcess` at launch time.
- `installer/src/version.rs` vs `listener/src/version.rs` — different jobs over one shared
  `common::version` (payload version vs own version). The launcher has none.
- `launcher/src/game_output.rs` (was `log.rs`, renamed in block 12), `listener/src/log.rs` and
  `common/src/log.rs` are three different jobs, not three copies: per-game stdio, a
  resolved-path handle, and the plumbing.
- `launcher/src/constants.rs` at 462 lines: ~250 of them are the `SETTINGS` table that
  `Config::default` (`config.rs:132`), `load` (`:208`) and `syncDefaults` (`:378`) all walk. A
  real config surface.
- The `config.toml` **schema** is single-sourced. Only its filename and its seed file are
  duplicated.
- `common::lease` and `common::constants::LAUNCHER_INSTANCE_MUTEX` are the model to copy: one
  crate owns the format, both sides call it.
- Thin files (`keeper.rs` 53, `instance.rs` 54, `order.rs` 57) are each one cohesive job. Not
  merge candidates.

---

## Audit — the files no block owned (2026-09-06)

Every `.rs` file in the tree was listed and the block table's owned-file lists subtracted from
it. What follows is the verdict on the remainder, so nobody re-derives it.

**Sound, needs nothing.** `common/src/{aumid,constants,log,time,utf16,version}.rs`,
`common/tests/time.rs`, `installer/src/{clipboard,image,main,payload,steam,version,wake}.rs`,
`installer/tests/{edit,font,image,payload,steam,volume,wake}.rs`, `keeper/src/playtime.rs`,
`launcher/src/{order,window}.rs`, `launcher/tests/{config,order}.rs`,
`listener/src/{alert,lib,main,version,volume}.rs`, `listener/src/trigger/{linux,mod}.rs`,
`listener/tests/{trust,version,volume}.rs`, `sigblock/src/{constants,lib}.rs`,
`sigblock/tests/{block,disk}.rs`, `testkit/src/paths.rs`, `trust/src/constants.rs`,
`trust/tests/attest.rs`, `xtask/src/{lib,report}.rs`, `xtask/tests/keys.rs`.

They are one cohesive job each, they duplicate no contract `common` now owns, and none of them
was part of the "written down two or three times" problem this refactor exists for. Checked
mechanically across the whole set:

- **Tier-1 banners: exactly one per file, everywhere.** No file in the workspace has two.
- **Per-item `#[allow]`: one, workspace-wide** — `installer/src/constants.rs:273`, which block
  14d deletes.
- **No `TODO`, `FIXME`, `todo!` or `unimplemented!` anywhere in any `src/`.**
- **No commented-out code, no changelog comments, no empty `catch`-equivalents.**

**Two findings, split out as block 14d** (a dead `#[allow(dead_code)]` const with its build.rs
step, and three `unwrap`/`expect` in library paths). **One optional split, block 14e**
(`installer/src/shell.rs`). Both specced below.

**Not a finding:** `launcher/target/` is a second, stale build directory holding artifacts from
an abandoned Slint UI. It is matched by `.gitignore:3`, so it is local disk only — `cargo clean`
or deleting it changes nothing in the repo.

---

## How this gets executed

**One subagent at a time. Never two.** Each agent owns one block, finishes it, and reports back
before the next is launched. Nothing runs in parallel — so no agent is left half-done when
credits run out, and no two agents ever hold the same file.

The loop, per block:

1. Launch **one** agent with the block's spec, the exact file list it owns, and the files it
   must not touch. The brief tells it to run the verification gate itself and report the real
   output.
2. It finishes. Check its work against the code — not against its own report.
3. Take its gate output at face value and show it to the user — do not re-run the gate. Re-run a
   command yourself only to chase down something that looks broken (a diff that doesn't match the
   report, a failure in what it pasted back). Running the gate twice as routine burns double the
   time and tokens for no new information.
4. Log one line in the progress table: block, files changed, the subagent's verification result.
5. Only then launch the next.

If a block fails verification, it is re-run or fixed before moving on — the next block is not
started on a broken tree.

**Model: `sonnet` for every block.** The blocks are implementation against a spec that is
already written, and the design calls (which rule wins, what the signature is, where the
boundary sits) are made in the brief before the agent starts, not by the agent. Blocks 1, 1b and
2 showed the briefs carry enough for that. If a block comes back weak, re-run that one block
rather than quietly escalating every block after it.

**Paused between blocks unless told otherwise.** The user is on credits, not a usage limit, so
agents are launched one at a time on an explicit go-ahead.

**No worktrees** — the user has files open in VS Code, and a worktree agent would edit a copy
their buffers never see.

### Standard brief preamble — paste into every subagent brief

> You are editing the Romzeta Rust workspace. Read `CLAUDE.md` in the repo root and
> `~/.claude/CLAUDE.md` before you start; both bind you. The rules that trip agents up most:
>
> - **Naming overrides Rust idiom**: `camelCase` functions/methods, `snake_case`
>   variables/parameters/struct fields, `PascalCase` types, `ALL_CAPS` constants, `snake_case`
>   files. `#![allow(non_snake_case)]` lives at the crate root once — never add per-item
>   `#[allow]`. Never rename anything to silence a linter. The one exception is a name fixed by
>   an external contract (trait method signatures, serde field names bound to the on-disk
>   format, FFI symbols, Win32 struct fields).
> - **Comments**: four tiers, exactly ten `#`/`=`/`-` on each side of the title.
>   `########## ALL CAPS ##########`, `========== Title Case ==========`,
>   `---------- lowercase ----------`, then plain `//`. **One tier-1 banner per file.** Explain
>   *why*, never *what*. No file-header essays, no changelog comments, no commented-out code.
>   Keep them short.
> - **No `unwrap()` / `expect()`** outside tests and `main`-level startup — propagate.
> - **Prefer `match` over `if let … else`.**
> - **No new dependencies** without asking first.
> - **No fake work**: no stubs, no TODO placeholders, no swallowed errors, no mock data in a
>   real code path.
> - **Do not run any git write command** — no `add`, `commit`, `push`, `checkout`, `stash`,
>   `reset`, `restore`, branch operations. Read-only git is fine.
> - **Do not bump any crate version.**
> - **Do not create any file that is not in your owned-file list** — especially not a `.md`
>   summary, report, or notes file. Put findings in your reply.
> - **Edit only the files listed as yours.** If a change seems to need another file, stop and
>   say so in your reply instead.
> - Build and verify before reporting. `cargo run -p xtask -- test`,
>   `cargo clippy --workspace --all-targets`, `cargo fmt --all -- --check`. Report the real
>   output, including failures.

---

## The block order

Code first, all of it, then the docs — because every doc describes code that is about to move.

`Est.` is roughly how long one agent takes on the block, not wall-clock for the session. The
whole remaining run is about **4 working days** of agent time.

| # | Block | Est. | Owns (and only these) |
|---|---|---|---|
| 1 | Launcher fails soft | 1 h | `launcher/src/{catalog,content,main}.rs`, new `launcher/tests/catalog_damage.rs` |
| 1b | `common::reg` raw-pointer lint | 45 min | `common/src/reg.rs`, `launcher/src/steam.rs`, `installer/src/{autoplay,font,listener}.rs` |
| 2 | Create the contract | 3 h | new `common/src/{cartridge,paths}.rs`, `common/src/lib.rs`, `common/Cargo.toml`, new `common/tests/cartridge.rs` |
| 3 | Installer adopts it | 2 h | `installer/src/{constants,catalog,listener,cartridge}.rs`, `installer/Cargo.toml`, `installer/tests/catalog.rs` |
| 4 | Launcher adopts it | 2 h | `launcher/src/{catalog,config,content,keeper,log,assets,constants}.rs`, `launcher/Cargo.toml` |
| 5 | Listener + keeper adopt it | 1.5 h | `listener/src/{constants,log,trust}.rs`; `keeper/src/{constants,main,run}.rs`; `common/src/lease.rs` |
| 6 | One catalog contract test | 45 min | new `common/tests/catalog.rs` (+ its `tests/common/mod.rs`) |
| 7 | Trust + version single-sourced | half a day | `trust/src/lib.rs`, new `trust/src/keyfile.rs`; `listener/build.rs`, `installer/build.rs`; `xtask/src/{keys,sign,main,manifest,release}.rs` |
| 8 | Create `common::win32` | 2 h | new `common/src/win32.rs`, `common/src/lib.rs`, `common/Cargo.toml` |
| 9 | Three crates adopt win32 | 2 h | `launcher/src/{tray,instance,constants}.rs`; `listener/src/trigger/windows.rs`, `listener/src/constants.rs`; `keeper/src/window.rs` |
| 10 | Split `installer/src/app.rs` | half a day | `installer/src/app.rs` → new `game.rs`, `jobs.rs`, into `cartridge.rs`; `lib.rs`, `ui/mod.rs`, `ui/games.rs` |
| 11 | Split `launcher/src/ui.rs` | 3 h | `launcher/src/ui.rs` → new `ipc.rs`, `page.rs`; `lib.rs` |
| 12 | Launcher sweep | 2 h | `launcher/src/log.rs`→`game_output.rs`, `config.rs`, `ui.rs`, `tray.rs`, `launch.rs`, `steam.rs`, `catalog.rs`, `ui/theme.js` |
| 13 | Installer sweep | 3 h | `installer/src/{copy,cartridge,app,work}.rs`, `installer/src/ui/{mod,games,listener}.rs` |
| 14 | Tooling sweep | 2 h | 4× `build.rs`, `testkit/src/*`, 7× `tests/common/mod.rs`, 2× `tests/version.rs`, `.graphifyignore`, `build.ps1`, `build.sh` |
| 14b | `catalog.json` gets one parser | 2 h | new `common/src/catalog.rs`, `common/src/lib.rs`; `installer/src/catalog.rs`, `launcher/src/catalog.rs`, `common/tests/catalog.rs` |
| 14c | The resume ledger's unfinished half | 4 h | `installer/src/{cartridge,progress,game,app,constants,detect}.rs`, `installer/src/ui/games.rs`, `installer/tests/resume.rs` |
| 14d | The unowned files' two leftovers | 1 h | `installer/src/constants.rs`, `installer/build.rs`, `launcher/src/assets.rs`, `sigblock/src/lib.rs`, `listener/src/version.rs` |
| 14e | Split `installer/src/shell.rs` — 🟢 optional | 1.5 h | `installer/src/shell.rs` → new `installer/src/gl_window.rs`; `installer/src/lib.rs` |
| 15 | Icons — **SKIPPED** | 30 min | `launcher/build.rs`, `keeper/build.rs`, `installer/build.rs`, `launcher/src/tray.rs` |
| 16 | `README.md` | 1 h | that file |
| 17 | `launcher/structure.md` | 1 h | that file |
| 18 | `installer/structure.md` | 1 h | that file |
| 19 | `listener/structure.md` | 45 min | that file |
| 20 | `SIGNING.md` + `listener/README.md` | 1 h | those two |
| 21 | The checklists | 1 h | 4× `TODO.md`, 8× `human_check_todo.md` |

The four `TODO.md` files have already had a stale-reference pass — every path that named a moved
or deleted file was corrected, and items the code already satisfies were ticked or narrowed.
Block 21's job is unchanged: the full rewrite from the code. That pass only removed what was
provably false, and touched no `human_check_todo.md`.

Original phase estimates these came from: stop the silent deaths ~1 hour · one home for the
cartridge contract ~1 day · one trust and version story ~half a day · one Win32 scaffold ~half a
day · split the two big files ~1 day · the mechanical sweep ~half a day. The doc blocks had no
estimate in the original plan; those are new.

**Block 15 is skipped.** It needs `launcher.ico`, `keeper.ico` and `installer.ico`, which do not
exist in the tree and which the user does not have. Three of the four binaries therefore keep the
default PE icon and the launcher's tray keeps `IDI_APPLICATION`. Nothing else depends on it — the
spec below stays so the block can be run the day the files exist.

**Blocks 14d and 14e come from an audit of every file no block owned** (2026-09-06). The verdict
on the rest of that set is in §Audit below: it is sound and needs nothing.

**Blocks 16-21 rewrite every doc from the code as it then stands** — not from the current prose,
which §0 shows is unverified and wrong in at least two places. Each agent is told to read the
source and describe what it finds, and to delete rather than carry forward anything it cannot
confirm in the code. CLAUDE.md §3 applies: a banner is a label, not an essay; no narration of
why an approach beat an alternative.

---

## The blocks — specs

### Block 14b — `catalog.json` gets one parser

Runs straight after block 14. A separate block rather than part of it because it touches no
build script, and two blocks must never hold the same file.

**Why.** After blocks 3 and 4 both programs share `Entry` and `CATALOG_FILE`, so the *type* and
the *filename* can no longer drift. What is still written twice is the **parse and serialize**:
`installer/src/catalog.rs:29-48` and `launcher/src/catalog.rs:32-53` each call `serde_json`
against the same file. Block 6 tried to pin the two together with a test and could not — the
build scripts forbid one binary linking both crates (constraint below). Moving the parser into
`common` closes the gap at the source instead: one reader, one writer, and a round-trip test
that needs no cross-crate link at all.

**What moves.** New `common/src/catalog.rs`, behind the existing `catalog` feature:

```rust
pub fn read(root: &Path) -> Result<Vec<Entry>, String>;   // Ok(vec![]) when absent or blank
pub fn write(root: &Path, rows: &[Entry]) -> io::Result<()>;
```

`read` takes the installer's current policy verbatim (`catalog.rs:25-28`): a **missing** file is
an empty list, because a volume can carry a `.cartridge` marker and no catalog yet; a file that
is *there* but unparsable is an **error**, because overwriting it would throw away a list we
could not read. `write` keeps the pretty-print and the trailing newline — that file is
hand-edited on a finished cartridge.

**What stays put — this is the part to get right.** Only the parser moves. Each crate keeps its
own policy, because they genuinely differ:

| Stays in | Keeps | Because |
|---|---|---|
| `launcher/src/catalog.rs` | fail-soft: log the reason, return `Vec::new()` | block 1 — the README tells people to hand-edit this file, and a stray comma must cost the covers, not the window |
| `launcher/src/catalog.rs` | the `isContained` filter and its `REFUSED` log line | the launcher drops rows the installer never would; that is a launcher rule |
| `launcher/src/catalog.rs` | `payload()` | it is the page's shape, not the file's |
| `installer/src/catalog.rs` | surfacing `read`'s `Err` to the wizard | the installer must refuse to overwrite what it could not read |
| `installer/src/catalog.rs` | `exePath`, `imagePath`, `toRelativeString` | they build catalog strings, they do not parse the file |

So `launcher::catalog::load` becomes: call `common::catalog::read`, log-and-empty on `Err`, then
the existing filter. `installer::catalog::{read, write}` become one-line delegations, or go
away with their callers re-pointed — whichever reads better once the bodies are gone.

**Then finish block 6.** With both halves in `common`, add the round trip to
`common/tests/catalog.rs`: write a fixture, read it back, and assert the launcher's filter keeps
every row. Drop the `installer` dev-dependency from `common/Cargo.toml` if nothing else needs
it, and delete the comment in `common/tests/catalog.rs` explaining why the launcher is not
linked.

**Verify** that `cargo tree -p listener --edges normal | grep serde` is still empty — the new
module is behind the `catalog` feature and the listener must not gain it.

#### The constraint this works around, left in place deliberately

`installer/build.rs`, `launcher/build.rs`, `keeper/build.rs` and `listener/build.rs` all call
`winres::WindowsResource::compile()`, which prints `cargo:rustc-link-lib=dylib=resource`. That
directive applies to **every** target of the crate, not just its `[[bin]]`, so any test binary
linking two of these crates carries two VERSION resources and dies at link time:

```
CVTRES : fatal error CVT1100: duplicate resource.  type:VERSION, name:1, language:0x0409
LINK : fatal error LNK1123: failure during conversion to COFF: file invalid or corrupt
```

Nothing shipped is affected — a bin only ever carries one. `winres` 0.1.12 offers no way to
scope the directive; fixing it means bypassing `compile()`, locating `rc.exe` independently and
emitting `cargo:rustc-link-arg-bins` instead. **Decided against**: it buys one test what a
smaller refactor buys properly, and it puts SDK discovery in the build path of all four
binaries. The cost of leaving it is that no future test can link two of these four crates —
if one ever needs to, this is why it will not compile.

### Block 14c — the resume ledger's unfinished half

The resume ledger arrived outside this plan — commits `2d5b597` and `1eb53c6`, plus a large
uncommitted orphan-discovery half that landed tangled with blocks 10 and 13. No block owns it,
so its gaps have no home. This is that home. Runs after 14b.

**The ledger, as built.** `installer/src/progress.rs` writes `games/<game_id>/upload_progress.txt`:
a source-folder header, a `:::::` separator, then one line per committed file. `copy::directory`
skips what `alreadyDone` confirms is both listed *and* the right length on disk, so a tampered or
deleted file is recopied. `apply` never pushes a game folder onto `created`, so `unwind` cannot
delete a resumable one. That core is sound; what follows is what is missing around it.

**Space check ignores the ledger.** `Plan::bytesToCopy` (`installer/src/cartridge.rs:123`) sums
`draft.bytes()` — the whole source — for resumed games too, so `spaceShortfall`
(`cartridge.rs:312`) can refuse a resume that only needs its last few hundred megabytes.
Subtract what the ledger already holds.

**A ledger-less folder in `games/` is merged into, silently.** Three things line up.
`progress::orphans` (`progress.rs:123`) drops any folder whose `transferred` comes back `None`,
so a folder with no ledger is never reported. `detect::takenGameIds` (`detect.rs:241`) builds
`taken` from catalog rows alone, so that folder's name is never reserved either. And
`Progress::prepare` (`progress.rs:165`) clears the folder only when a ledger names a *different*
source — no ledger takes the `None => {}` arm (`progress.rs:182`) and copies straight in.
A `games/foo/` that no catalog row names and no ledger describes is therefore invisible to both paths, and the next
game whose name slugs to `foo` writes its files in among the stale ones while the catalog
records the result as whole. Reachable from a cartridge written before `2d5b597` and interrupted,
or from a folder put there by hand. `prepare` already has the right guard for the
ledger-present case; extend it to absence, or teach `orphans` to report a ledger-less folder so
its id is at least reserved.

**A resumed draft is drawn as a fresh one.** `installer/src/ui/games.rs:309` passes
`keeping: None` into `details(...)`, so the cover row shows the yellow "None chosen."
(`games.rs:489`) while the same row says "Ready." (`games.rs:327`) — because `Draft::blocker` is
satisfied by `resume_cover`. Nothing anywhere tells the user the game is resuming `games/<id>`.

**`existingCover` misses the legacy layout.** `progress.rs:139` reads only `IMAGES_DIR`
(`assets/images`), never `LEGACY_IMAGES_DIR`, which `contract::imageFile`
(`common/src/cartridge.rs:46`) still accepts.

**The module doc overstates durability.** `progress.rs:11-13` says a line counts as committed
only once its newline is on the drive, but `addFile` (`:237`) does `writeln!` with no
`sync_data` — only `prepare` (`:194`) syncs. The failure direction is safe: a lost line means a
recopy. Either sync or correct the doc. Do not leave both.

**`CHECK_PROGRESS_FILE` is a declared stub.** `installer/src/constants.rs:184`, with the comment
"Nothing writes this yet — no pass reads a copy back." Unused workspace-wide. Decide: build the
verify pass, or delete the constant. CLAUDE.md §5 forbids leaving it as it is.

**fmt is red.** `cargo fmt --all -- --check` fails at `installer/src/app.rs:233` (a collapsible
`if repairable && let Err(...)`) and `installer/src/game.rs:219` (`Draft::resuming`'s signature,
109 chars). Both are in this block's files. Clear them and the gate is green again.

**Untested app-level half.** Nothing covers `Draft::resuming` (`game.rs:222`), `plan()`'s
resume-id reservation (`cartridge.rs:206`), `App::chooseVolume`'s auto-offer (`app.rs:250`), or
`Orphan::cover` / `existingCover` — `installer/tests/resume.rs:233` never writes a cover.

Also noticed and deliberately left out: `Job::estimateEta` (`work.rs:178`) starts its clock on
the first *skipped* file, so a resume's early estimate carries the whole stat-walk in `elapsed`
with `moved` still at zero. The EMA converges and nothing wrong is ever shown — `moved == 0`
returns `None`. Cosmetic, and `work.rs` is block 10's file, not this one's.

Owns: `installer/src/{cartridge,progress,game,app,constants,detect}.rs`,
`installer/src/ui/games.rs`, `installer/tests/resume.rs`.

### Block 14d — the unowned files' two leftovers

From the 2026-09-06 audit of every file no block owned. Two findings, both CLAUDE.md
compliance rather than structure. Nothing here changes behaviour.

**1. 🔴 `LAUNCHER_CATALOG` is a declared stub.** `installer/src/constants.rs:273` carries
`#[allow(dead_code)]` over a const whose own doc says *"Never read"*, and `installer/build.rs:98`
still generates the `launcher-catalog.json` it includes. Nothing reads either — the compiler
confirms it, which is why the attribute is there. The same shape as `CHECK_PROGRESS_FILE`, which
block 14c deleted under CLAUDE.md §5. **Delete the const, its doc, and the build.rs step that
writes the file**; the launcher seeds its own empty catalog in `content::ensureLayout` and the
installer writes a real one from the games the user chose, so neither side loses anything. This
is also the **only per-item `#[allow]` left in the workspace** — removing it makes that count zero.

**2. 🟡 Three `unwrap()`/`expect()` in library paths.** CLAUDE.md §8 exempts tests and
main-level startup. These three are neither:

| Site | Now | What to do |
|---|---|---|
| `launcher/src/assets.rs:130` and `:137` | `.unwrap()` on `Response::builder().body(..)`, per webview request | `handleRequest`'s return type is fixed by wry's custom-protocol contract — it cannot return a `Result`, so this **cannot be propagated**. Build the response infallibly instead (`Response::new(body)` plus `headers_mut()`), so no fallible call remains. |
| `sigblock/src/lib.rs:136` | `u32::try_from(signature.len()).expect(..)` in `attach` | `attach` is infallible today and its callers can take a `Result`. Propagate, or saturate the length — either way no `expect`. |
| `listener/src/version.rs:18` | `parse(env!("CARGO_PKG_VERSION")).expect(..)` | `installer/src/version.rs` already returns `Option<Version>` from the same call and the launcher has no copy at all. Match the installer: return `Option<Version>` and let `print` decide. `xtask version` already catches a malformed manifest at build time, so nothing is lost. |

**Left alone deliberately, do not touch:** `installer/src/shell.rs`'s ten `expect`s are GL and
window creation with no recovery path, reached once from `main` — that is the §8 startup
exemption, and the block that would touch them is 14e. `testkit/src/*` is test code.
`build_support/embed_resources.rs` is a build script. `installer/src/jobs.rs:178`,
`installer/src/ui/games.rs:105`/`:113`, `launcher/src/content.rs:23`/`:25`,
`launcher/src/ui.rs:123` and `xtask/src/main.rs:141` all sit in files a landed block already
owned and gated; they are not this block's to reopen.

Owns: `installer/src/constants.rs`, `installer/build.rs`, `launcher/src/assets.rs`,
`sigblock/src/lib.rs`, `listener/src/version.rs`.

### Block 14e — split `installer/src/shell.rs` — 🟢 optional

At 477 lines `shell.rs` is the largest file no block owned, and it holds two jobs — the same
reason blocks 10 and 11 split `app.rs` and `ui.rs`:

- `run` plus `impl ApplicationHandler for Shell` plus `impl Shell` (lines 32-294): the winit
  event loop, egui integration and per-frame paint.
- `GlWindow` (lines 366-477): the window, GL context and surface. Its own doc says it was
  *"lifted from `egui_glow`'s `pure_glow` example, which took it from `eframe` — there is one
  correct way to spell this and it is not interesting."* That is a self-description of a file
  boundary.

Move `GlWindow` to a new `installer/src/gl_window.rs` and declare it in `installer/src/lib.rs`.
The platform helpers (`isPaste`, `paste`, `copy`, `openUrl`) stay in `shell.rs` — they belong to
the event loop that calls them, and `paste`/`copy` are already one-line delegations to
`installer/src/clipboard.rs`.

**Optional** because `shell.rs` breaks no rule as it stands: one tier-1 banner, no duplication,
and the second job is a vendored blob that is never edited. Run it only if the user wants the
file count over the line count.

### Block 15 — icons — SKIPPED

Add `res.set_icon(...)` to `launcher/build.rs`, `keeper/build.rs` and `installer/build.rs`, and
switch `launcher/src/tray.rs:177` from `IDI_APPLICATION` to the launcher's own resource, the way
`listener/src/trigger/windows.rs:267` already does.

**Needs `launcher.ico`, `keeper.ico` and `installer.ico`, which do not exist in the tree.** The
user does not have them, and has skipped the block. Left here so it can be run unchanged the day
the three files land in the repo.

### Blocks 16-21 — docs and checklists

One agent per file. Each reads the source as it then stands and writes what it finds. Anything
it cannot confirm in the code is deleted, not carried forward. Block 21 must also **add the
`tests/*.rs` files and the `.md` files to the `human_check_todo.md` lists** — no list currently
covers them (§0).

---

## Flagged, deliberately not in this plan

**The launcher spawns `keeper.exe` unverified** (`launcher/Cargo.toml` has no `trust` dep;
`launcher/src/keeper.rs:29`). The one program running off removable media verifies nothing,
while the listener refuses an unverified launcher in the same folder. Closing this means giving
the launcher `trust` plus baked-in anchors — a behaviour change, outside the agreed scope.
Block 7's shared anchor codegen is built so this is a small follow-up.

Also noted only: splitting `backdrop.js`, a JS-side parity test for `order::normalize`, and
giving `keeper.exe` `--version` / `--signature`.

---

## Verification

Nothing here changes what any program does, so the bar is "identical behaviour, smaller tree".

**Per block, before the next agent is launched** — all three, run by the subagent as part of its
brief and reported back verbatim. The main session reads the diff, not the gate output twice;
see step 3 of the loop above:

```
cargo run -p xtask -- test              # must stay at the running total, 0 failed
cargo clippy --workspace --all-targets  # must stay at 0 errors
cargo fmt --all -- --check              # must not add a new unformatted file
```

Green, with the real output shown to the user, or the block is fixed before anything else
starts.

**The gate needs a payload first.** On a tree with no `target/release/`, `cargo run -p xtask --
test` ends in `error: tests failed in common, installer` — which is not a test failure at all.
`installer/build.rs` refuses to compile without `launcher.exe`, `listener.exe` and `keeper.exe`
beside it, so those two crates' tests never run. Run `cargo run -p xtask -- release` once first;
after that the gate reports the real 119. An agent that reads that error as a regression will
chase a bug that is not there.

`fmt` was added to the gate after block 2: block 1 left two files unformatted and neither of the
other two commands noticed.

**Milestone checks, beyond the per-block gate:**

1. **Version gate**: `cargo run -p xtask -- version`. After block 7, confirm every crate still
   passes *and* that a deliberately malformed version now fails where it previously passed.
2. **Full signed build**: `cargo run -p xtask -- release`, then
   `cargo run -p xtask -- verify target/release/{launcher,listener,keeper,installer}.exe`. After
   block 7 this checks roles — confirm each binary reports its own role, and that a deliberately
   mis-signed binary now fails.
3. **Block 1 (manual)**: put a stray comma in a cartridge's `catalog.json` and run
   `launcher.exe`. Before: nothing happened at all. After: an empty shelf, and
   `logs/launcher.log` names the file and the parse error. Then mark the cartridge folder
   read-only and confirm it still opens.
4. **Blocks 3-5 end-to-end (manual)**: write a cartridge with the installer, unplug and replug
   it with the listener running, confirm from `listener.log` that it verified and launched.
   Click a cover; confirm `keeper.exe` starts,
   `%LOCALAPPDATA%\Romzeta\active_game_lease.txt` appears, and `games/<slug>/counter.txt` ticks.
5. **Blocks 8-9 + 15 (manual)**: both tray icons appear, show their menus, and remove themselves
   on exit; the keeper is one Task Manager entry under "Romzeta"; and all four exes show a real
   icon in Explorer.
6. **Blocks 10-13 (manual)**: walk the installer wizard both ways — create, then reopen to edit,
   add a game, remove a game, change the key — and cancel a copy midway to confirm the cancel
   path still reports "cancelled" rather than a generic failure.
7. **Graph**: `graphify update .` after block 14 — **done**. `runTest()` is no longer a god
   node; the graph's hubs are now `App`, `Job`, `Entry` and `Plan`.

---

## Progress log

One line per block, appended as each agent finishes and its verification passes. The gate output
quoted is the subagent's own; what the main session checks before writing a row is the diff
against the code.

| # | Block | Status | Files changed | Gate result |
|---|---|---|---|---|
| 1 | Launcher fails soft | **done** | `launcher/src/{catalog,content,main}.rs`, new `launcher/tests/catalog_damage.rs` | tests 105/105 pass · clippy blocked by pre-existing `common/src/reg.rs` (see 1b) |
| 1b | `common::reg` raw-pointer lint | **done** | `common/src/reg.rs`, `launcher/src/steam.rs`, `installer/src/{autoplay,font,listener}.rs` | tests 105/105 · **clippy 0 errors — workspace compiles under clippy for the first time**; 6 pre-existing warnings left for blocks 9/12/13/14 |
| 2 | Create the contract | **done** | new `common/src/{cartridge,paths}.rs`, new `common/tests/cartridge.rs`, `common/src/lib.rs`, `common/Cargo.toml`, `common/tests/common/mod.rs` | tests **109**/109 (4 new, 27 checks) · clippy 0 errors · fmt clean · serde runtime edges 0 in listener/keeper/common, 3 with `--features catalog` |
| 3 | Installer adopts it | **done** | `installer/Cargo.toml`, `installer/src/{constants,catalog,listener,cartridge,app}.rs`, `installer/src/ui/mod.rs`, `installer/tests/catalog.rs` | tests 109/109 · clippy 0 errors · fmt clean but the known outlier. `constants.rs` keeps `LAUNCHER_NAME`/`KEEPER_NAME` as `pub use common::cartridge::…` rather than deleting them — `volume.rs` and `tests/volume.rs` were outside the block's remit |
| 4 | Launcher adopts it | **done** | `launcher/Cargo.toml`, `launcher/src/{catalog,config,content,keeper,log,assets,launch,ui}.rs`, `launcher/tests/catalog.rs` | tests 109/109 · clippy 0 errors · fmt clean but the known outlier. `Game` is now `pub type Game = common::cartridge::Entry`. Two intended behaviour changes shipped: strict `gameDir`/`isContained`, and `logs/<slug>/` on `_`. `launcher/src/constants.rs:LOG_FILE` stays a literal — a `const` cannot concatenate another crate's `const`; block 12's `Log` handle is where it goes |
| 5 | Listener + keeper adopt it | **done** | `common/src/lease.rs`, `listener/src/{constants,log,trust}.rs`, `keeper/src/{constants,main,run}.rs`, `launcher/src/ui.rs` | tests 109/109 · clippy 0 errors · fmt clean but the known outlier · serde runtime edges 0 in listener and keeper. `Lease.cartridge_root` dropped. `keeper/src/constants.rs`'s `LOG_FILE` became `fn logFile() -> PathBuf` built on `LOGS_DIR` |
| 6 | One catalog contract test | **done, narrowed** | new `common/tests/catalog.rs`, `common/tests/common/mod.rs`, `common/Cargo.toml` | tests **112**/112 (3 new, 30 checks) · clippy 0 errors · fmt clean but the known outlier. Could not link both crates — see the winres finding below |
| 7 | Trust + version single-sourced | **done** | new `trust/src/keyfile.rs`; `trust/src/{lib,constants}.rs`; `listener/{build.rs,Cargo.toml}`; `installer/build.rs`; `xtask/src/{keys,sign,main,manifest,release,constants}.rs`; `xtask/Cargo.toml`; `xtask/tests/{manifest,sign}.rs` | tests **113**/113 · clippy 0 errors · fmt clean but the known outlier. `xtask version` passes; all four release exes verify with their own role; a keeper renamed `launcher.exe` is now **REFUSED** where it passed before |
| 8 | Create `common::win32` | **done** | new `common/src/win32.rs`, `common/src/lib.rs`, `common/Cargo.toml` | tests 113/113 · clippy 0 errors, the 5 known warnings only · fmt clean but the known outlier. No call site changed, so the duplication is still there until block 9 — that is by design. An abrupt PC shutdown mid-block corrupted the dev build cache (`Unsupported archive identifier` on three rlibs); `cargo clean --profile dev` cleared it, no source lost |
| 9 | Three crates adopt win32 | **done** | `launcher/src/{tray,instance,constants}.rs`, `launcher/Cargo.toml`; `listener/src/trigger/windows.rs`, `listener/src/{constants}.rs`, `listener/Cargo.toml`; `keeper/src/window.rs`, `keeper/Cargo.toml` | tests 113/113 · clippy 0 errors, the 4 known sites only · **fmt completely clean for the first time**. −473 lines across the three crates. Menu ids became indices beside their labels; `Win32_System_LibraryLoader` dropped from all three crates and `Win32_Graphics_Gdi` from two |
| 10 | Split `installer/src/app.rs` | **done** | new `installer/src/{game,jobs}.rs`; `installer/src/{app,cartridge,lib}.rs`; `installer/src/ui/{mod,games}.rs` | tests all green, 0 failing · clippy 0 errors, 6 pre-existing warnings (the known 5, plus `for_kv_map` at `ui/mod.rs:32` noticed this pass, unassigned until now — falls to block 13) · fmt clean but the known `ui/mod.rs` outlier. `app.rs` 897→352 lines; `App::goto` added, `back_target`→`backTarget` moved beside `Screen` |
| 11 | Split `launcher/src/ui.rs` | **done** | new `launcher/src/{ipc,page}.rs`; `launcher/src/{ui,lib}.rs` | tests **118**/118 · clippy 0 errors, 6 pre-existing warnings only (2× `collapsible_if` in `ui.rs` shifted to lines 270/271) · fmt clean for launcher, installer's known `ui/mod.rs` outlier unaffected. `ui.rs` 436→381 lines; four loop locals collapsed into one `LoopState`; `ipc::handleIpc` gets 2 unit tests |
| 12 | Launcher sweep | **done** | `launcher/src/log.rs`→`game_output.rs` (new `Log` handle, 27 `appendLine` call sites collapsed), `launcher/src/{config,tray,launch,steam,catalog,ui,ipc,lib,main}.rs`, `launcher/src/ui/theme.js` | verified via diff review + isolated runs, not a clean full-suite pass — see note below. `cargo test -p launcher`: 22/22 (was part of the 118 baseline). Clippy 0 errors, 4 pre-existing warnings only (2× `collapsible_if` in `ui.rs` fixed). `cargo fmt -p launcher`: clean. **Full `cargo run -p xtask -- test` was flaky on this machine** — 4 consecutive attempts (incl. one after `cargo clean -p installer`) all failed identically with `LNK1104: cannot open file …\volume-4119580cc42dbada.exe` plus `Blocking waiting for file lock on build directory`, pointing at background lock contention (likely rust-analyzer in the open VS Code windows), not block 12's code: block 12 touches no installer file, and `cargo test -p installer --test volume` passed 4/4 standalone twice. User approved proceeding on this evidence rather than blocking on the full-suite gate |
| 13 | Installer sweep | **done** | new `installer/src/{jobs,ui/widgets}.rs` (created earlier in block 10/carried; `widgets` new here), new `trust/src/verify.rs`; `installer/src/{cartridge,app,work}.rs`, `installer/src/ui/{mod,games,listener}.rs`; cross-crate: `installer/src/volume.rs`, `listener/src/trust.rs`, `trust/src/lib.rs` | tests **119**/119 · clippy 0 errors, 2 pre-existing warnings only (`keeper/src/run.rs:50` assign_op_pattern, `listener/src/trust.rs:95` useless_format — both untouched by this block, fall to block 14) · fmt clean workspace-wide, including the long-standing `ui/mod.rs` outlier finally cleared. New `cartridge::Failure` enum (`Cancelled`/`Message`) replaces string-matching `"cancelled"`; `trust::verify::{verifyFile,verifyAndHold}` single-sources the FILE_SHARE_READ-only verify-then-exec lock, `installer/src/volume.rs` and `listener/src/trust.rs` both delegate to it; `ui/widgets.rs` collapses repeated `colored_label`/heading `RichText` call sites; `staleLauncher`/`staleKeeper` merged into one `staleBanner(..., Banner)`. Full `cargo run -p xtask -- test` passed clean this run (no LNK1104 recurrence) |
| 14 | Tooling sweep | **done** | new `build_support/embed_resources.rs`; `testkit/src/{lib,report}.rs`; 7× `tests/common/mod.rs`; `launcher/tests/version.rs`, `installer/tests/version.rs`; 4× `build.rs`; `xtask/src/{release,main,constants}.rs`; `build.ps1`, `build.sh`, `.graphifyignore`; `listener/src/trust.rs`, `keeper/src/run.rs` | tests **119**/119 · clippy **0 errors, 0 warnings — the workspace is clean for the first time** · fmt clean. `LONGEST_TEST_NAME` deleted from all seven crates: now one `const` in `testkit/src/report.rs` beside `LONGEST_VALUE`, and `testkit::harness!()` collapses each copy to one line (−76 lines across the seven). **Two spec items were narrowed against the code, deliberately**: (a) "compute the column width from the rows it printed" is not implementable — `beginRun` writes the header before any row exists and rows stream live, and nothing knows when a run is over (`report.rs:92-95`); one shared const is the implementable form of "delete it entirely". (b) "both scripts become a one-line delegation" is wrong — `build.ps1` also owns the rustc-toolchain stamp + auto-clean, the size listing and the `target/` size warning, none of which `build.sh` has or belong in xtask; **only the keygen check moved**, and `--no-keygen`/`-NoKeygen` now plumbs through to `xtask release`. `embedResources` shared by `include!` rather than a new crate, to keep `xtask/tests/manifest.rs` out of a block that does not own it. Note: each version test needs `::common::version::parse` — the test file's own `mod common;` shadows the crate name |
| 14b | `catalog.json` gets one parser | **done** | new `common/src/catalog.rs`; `common/src/lib.rs`, `common/Cargo.toml`, `common/tests/catalog.rs`; `installer/src/catalog.rs`, `launcher/src/catalog.rs` | tests **127**/127 (1 new) · clippy 0 warnings · fmt clean · `cargo tree -p listener --edges normal \| grep serde` still **empty**. `common::catalog::{read,write}` behind the existing `catalog` feature; installer's `read`/`write` are one-line delegations, launcher's `load` keeps its fail-soft, its `isContained`/`REFUSED` filter and `payload()`. **First pass regressed 2 of 3 `launcher/tests/catalog_damage.rs` tests** — folding the launcher's log vocabulary into the installer's message text lost the `UNREADABLE`/`UNPARSABLE` markers, and a *missing* catalog logged nothing at all, the exact silent case block 1 exists to kill. Cause was the brief, not the agent. Fixed by returning `catalog::Damage::{Unreadable,Unparsable}` instead of a bare `String`: the installer maps it to `String` and is unchanged, the launcher matches on it and adds its own existence check. The test file was never edited and passes as written. Block 6's narrowing is now closed — `common/tests/catalog.rs` runs the round trip against `common` alone, the `installer` dev-dependency is gone, and a `common = { path = ".", features = ["catalog"] }` self-dev-dependency turns the feature on for `cargo test -p common` |
| 14c | The resume ledger's unfinished half | **done** | `installer/src/{cartridge,progress,game,app,constants}.rs`, `installer/src/ui/games.rs`, `installer/tests/resume.rs` (`detect.rs` needed no change) | tests **126**/126 (7 new) · clippy 0 errors 0 warnings · **fmt clean — the two post-block-14 sites cleared**. New `progress::transferredBytes` + private `Plan::bytesRemaining` feed `requiredBytes` alone; `bytesToCopy` deliberately still counts a resumed game whole, because `apply`'s progress `total` is measured against it and `done` counts skipped bytes too. Item 2 resolved in `prepare`, not `orphans`: a ledger-less folder now takes the same `remove_dir_all` arm as a ledger naming a different source — reserving the id would only redirect a future collision and leave the stale folder forever. `existingCover` now reads `LEGACY_IMAGES_DIR` too. Doc corrected rather than a per-file `sync_data` added. `CHECK_PROGRESS_FILE` deleted, confirmed unused workspace-wide |
| 14d | The unowned files' two leftovers | not started | — | — |
| 14e | Split `installer/src/shell.rs` (🟢 optional) | not started | — | — |
| 15 | Icons | **skipped** — the user does not have the 3 `.ico` files | — | — |
| 16 | `README.md` | not started | — | — |
| 17 | `launcher/structure.md` | not started | — | — |
| 18 | `installer/structure.md` | not started | — | — |
| 19 | `listener/structure.md` | not started | — | — |
| 20 | `SIGNING.md` + `listener/README.md` | not started | — | — |
| 21 | The checklists | not started | — | — |

**Correction to rows 13 and 14, added after the fact.** Both report `fmt` clean workspace-wide,
and both were true when they ran. `cargo fmt --all -- --check` then failed at
`installer/src/app.rs:233` and `installer/src/game.rs:219` — code written after those gates, in
the resume ledger's second half and block 10's split. Block 14c cleared both; `fmt` is green
again. The rows are left as written: the log is a record of what each gate reported, not a
status board.

**14c ran before 14b**, against the order above. 14c owned the two red `fmt` sites and the
silent-merge bug; 14b was pure deduplication. The two share no file, so the swap cost nothing
and 14b's gate started green.

**`common::catalog::write`'s `.expect`, fixed in the main session** (2026-09-06, no block).
14b carried `.expect("catalog entries always serialize")` into a library path against CLAUDE.md
§8, because its brief said to move the installer's body verbatim. Now `serde_json::to_string_pretty(rows)?`
— `serde_json::Error` converts into `io::Error`, so the existing `io::Result<()>` signature and
every caller are unchanged.

Version bumps are **not** part of any block. Per CLAUDE.md they happen when the user says
"done", and committing is never implied by finishing.
