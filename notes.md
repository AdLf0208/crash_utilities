# Crash Utilities — port notes (P3 logic tier, sixth port)

Ported from **Crash Utilities 9.0.4** (`Darkere/CrashUtilities`, MIT) for
Minecraft Java 1.21.1 NeoForge. Local-only port.

Status: `ported-partial` — slice 1 implements `cu e remove items` and `cu help`;
slice 2 adds `cu callItemClear`, `cu tp <dimension> <x> <y> <z>` and
`cu unstuck`. Permission level 2, both roots `cu` and `crashutilities`, entity
aliases `e`/`entities`/`entity`. The rest of the upstream command set is
deferred or blocked by pin APIs (table below).

**Format (2026-11-18):** the port is one flat SDK package (`api = "0.2"`, version
**0.2.0**), not the retired `.hnmod`. Everything below §"Behaviour implemented" was
written for the 0.1.0 bundle and is kept as history; §"Migration to the SDK format"
at the end records what moved, what maps where, and the numbers to reproduce.


## Behaviour implemented

### Slice 1

- **`cu e remove items`** — removes every item entity in the command player's
  level and answers `Removed N Entities`. The pin lists item entities by box and
  the level keeps its dropped items in one list, so one very large box around
  the player covers all loaded drops. Upstream walks every level; ours is the
  level in place (documented deviation).
- **`cu help`** — prints the implemented lines (upstream's own help list is
  stale and advertises commands this slice does not have).

### Slice 2 — `cu callItemClear`

Upstream semantics (file:line at commit `8ac8a96`):

| Behaviour | Evidence |
|---|---|
| Literal `callItemClear`, no arguments, registered under the level-2 root | `CrashUtilCommands/ItemClearCommand.java:17-21`; `CrashUtils.java:112` |
| Disabled config answers `ItemClears are not enabled in the config` | `ItemClearCommand.java:25-32` |
| Manual run counts item entities and broadcasts `<N> Item Entities in World. Limit is set to <max>` on the next tick | `ItemClearCommand.java:26-29`; `ClearItemTask.java:62-70` |
| Below the limit: nothing else happens | `ClearItemTask.java:70` |
| At/above the limit: warnings at `(last - warning)` seconds and a clear at `last` seconds, where `last` is the largest warning | `ClearItemTask.java:49-50,71-106` |
| At clear time it re-counts and clears only when `size > maximum`; broadcasts `N Items cleared` or `Item Clear prevented. Only N items on the ground` | `ClearItemTask.java:78-92` |
| A `title @a` `ITEMCLEAR INCOMING!` (dark red) runs when the countdown starts | `ClearItemTask.java:109-115` |
| Defaults: enabled `false`, timer 30 min, maximum 1000, warnings `5,20`, title true, titletext `ITEMCLEAR INCOMING!`, warningtext `ITEMCLEAR IN % SECONDS` | `ServerConfig.java:30-39` |
| `timer = 0` means a 10-second period | `ClearItemTask.java:51-54` |
| The periodic task starts on server start | `CrashUtils.java:146-152`; `ClearItemTask.java:43-55` |
| The shared next-tick queue always supplies the overworld, so a command typed elsewhere still clears the overworld | `CrashUtils.java:198` |

There is **no radius** and no argument: the brief's "radius" does not exist in
9.0.4. The count is the whole level (upstream: the overworld). The port keeps
that shape: the manual command counts and clears the command player's level (the
level in place at the pin).

Port shape:

- `config/crashutilities.toml` (beside `options.txt`, via `native_config_dir`,
  API 26) is read/written at `server_about_to_start` (API 44). Keys keep the
  upstream names (`enabled`, `timer`, `maximum`, `warnings`, `title`,
  `titletext`, `warningtext`). Defaults are upstream's, including
  `enabled = false`.
- `/cu callItemClear` answers the disabled message when disabled; otherwise it
  counts the acting player's level, answers the count message, and — at or above
  the limit — starts a tick countdown (`warnings` seconds, 20 ticks/second).
  Warnings are broadcast, the title command runs at the first tick (where
  `native_run_command` is allowed), and the clear re-counts and removes with
  `native_item_entities`/`native_set_item_entity` (API 42). One countdown at a
  time; a second command answers `Item clear already scheduled`.
- The periodic check uses the same cycle every `timer` minutes (10 seconds when
  0) on the level in place. It starts at the configured interval, not
  immediately, so a fresh world is not checked at tick 0.
- Config is loaded once at server start; the pin has no config-reload hook in
  this slice (upstream restarts its task on reload).

### Slice 2 — `cu tp` and `cu unstuck`

Upstream semantics:

| Behaviour | Evidence |
|---|---|
| `cu tp <player> <pos> [dim]` teleports an online player (or an offline fake player) and reports `Teleported <name> to <pos>` | `PlayerCommands/TeleportCommand.java:23-33,39-113` |
| `pos` is a block pos; Y=0 is replaced by the heightmap's motion-blocking height; the teleport uses `x + 1` | `WorldUtils.java:58-69` |
| `cu unstuck <name>` sends the player to the overworld shared spawn, reducing to `tp` semantics; reports `Sent Player <name> to Spawn` | `PlayerCommands/UnstuckCommand.java:22-27,31-54` |
| `unstuck` on an **online** player never sets its success reference and then unboxes it (an NPE) | `UnstuckCommand.java:34,48` |
| Both commands require permission level 2 | `CommandUtils.java:21`; `CrashUtils.java:107-142` |

The pin has no direct player-position write API and no shared-spawn API.
`native_run_command(line)` (API 21) exists but returns false inside a player
hook (`lan_acting` is set), so the port queues the console line from
`perform_command` and runs it at `server_tick` (API 4), where no player's state
is swapped in. This is the same deferred route ElevatorID/FTB Essentials use.

Port shape and deviations:

- `/cu tp <dimension> <x> <y> <z>` acts on the calling player (the brief's
  syntax), not on an arbitrary player name: the pin cannot load offline
  playerdata, and a name would be a silent no-op for offline players. The
  dimension word accepts the bare and `minecraft:`-prefixed spellings of the
  pin's three levels. Unknown dimensions are refused with
  `Unknown dimension <word>` and nothing is queued. Out-of-range coordinates
  are refused with the usage line.
- `/cu unstuck` acts on the calling player and moves them to the **highest safe
  standing spot in their current column** (feet and head passable, solid block
  below, no fluid), not the overworld spawn: the pin has no spawn-position API.
  A buried player is lifted out; a player already on the surface is re-placed at
  the same spot. If the column has no safe spot (void, lava surface), the
  command answers `No safe spot found for <name>`.
- The teleport line is `execute in <dimension> run tp <player> <x> <y> <z>`;
  unstuck uses `x.5 <y> z.5`. Success is reported to the player as
  `Teleported <name> to <dimension> <x> <y> <z>` /
  `Sent Player <name> to a safe spot at <x> <y> <z>`; a refused
  `native_run_command` answers `Unable to teleport <name>`.
- `callItemClear`'s uppercase literal cannot be a pin command-tree literal
  (literals are lowercase only), so the tree declares `callitemclear`; the
  handler accepts both spellings. The raw line reaches `perform_command` because
  the server routes by the registered first word (`cu`).

## Hooks

The 0.1.0 bundle's plan (historical; the SDK package has no plan — see
§"Migration to the SDK format"):

| Hook | Helper | What it does |
|---|---|---|
| `register_commands` (v1, API 8) | `register.rs` | Pushes the `/cu` usages at permission level 2. |
| `server_about_to_start` (v1, API 44) | `about.rs` | Loads or writes `config/crashutilities.toml`. |
| `perform_command` (v1, API 8) | `perform.rs` | Parses the raw line, answers help/clear/tp/unstuck, queues teleports. |
| `server_tick` (v1, API 4) | `tick.rs` | At `ServerTickEnd` of a running tick: runs queued `/tp` lines, advances the countdown, runs the periodic check. |
| `entity_tick_listened` (v1, API 146) | `tick_entity_listened.rs` | Says yes, so the game tells entity ticks at all. |
| `entity_tick_pre` (v1, API 146) | `tick_entity.rs` | Tracks `(dimension, kind)` per ticking entity for `/cu e`. |


## Gaps

- `e remove regex`: a regex filter needs a crate (`regex`), and a port may not add
  one; `e remove <type>`/`hostile` and `e entityData`/`find` are implemented
  (slice 3, over `entity_tick_pre`'s tracked ids).
- `blockentity *`: no block-entity enumeration/removal API.
- `i *` (inventory read/remove/open), `memoryCheck`: no APIs
  (other-player inventories, heap sampling).
- `chunks` forms: the 0.2.3 nearest-first substitute, the 0.2.4 faithful
  `bylocation <loc>` status filter, the 0.2.5 faithful `byticket <tic>`
  ticket filter, and 0.2.6 `<dimension>` scope for all three are
  implemented, plus 0.2.7 sectioned `all` forms for all three; the plain
  `cu chunks`
  counts are **not** implemented (`blocked(census-propagation-drift)` —
  measured in game, see the chunkcounts section).
  `PRIMED`/`PARTIALLYGENERATED` reply header-only and `ender_pearl`/`start`/
  `post_teleport`/`unknown` stay silent at this pin (no live source: see the
  0.2.4/0.2.5 mapping tables).
- `tp <player>` / offline playerdata: no playerdata load/save API. Only the
  calling player can be teleported.
- `unstuck <name>` / overworld spawn: no shared-spawn API; the port's safe-spot
  rule is the documented substitute.
- ~~Config reload~~: **closed by the SDK format** — `config_reloading` re-reads the
  file and restarts the period (see §"Migration to the SDK format").
- `cu help` text is English literals (a native package has no lang pipeline for a
  readout line); translation keys are a follow-up.


## In-game check

`tools/e2e.sh` launches a creative headless world with
`config/crashutilities.toml` (`enabled = true`, `maximum = 1`, `warnings = "2"`),
moves to The End, and:

1. summons five drops + a `NoAI` cow in The End and three control drops on a
   stone shelf in the Nether;
2. runs `cu callItemClear` and asserts the count message, the
   `ITEMCLEAR IN 2 SECONDS` warning, `5 Items cleared`, 0 End items, the cow
   still present, and the Nether shelf still holding its drops;
3. runs `cu tp nowhere 0 70 0` and asserts `Unknown dimension nowhere`, the same
   dimension and position;
4. runs `cu tp the_nether 10 70 10` and asserts the Nether and a position near
   `10 70 10`;
5. buries the player in stone and runs `cu unstuck`, asserting the safe-spot
   message and a position at `y = 72`.

`COUNTERFACTUAL=1` runs `cu help` instead of the clear; the five End drops must
stay, proving the countdown (not the wait) removes them.

## Upstream source

**Crash Utilities 9.0.4** — <https://github.com/Darkere/CrashUtilities>, analysed at
commit `8ac8a96341dc06285af501ee83cc7f254a00dbfc` (2026-01-21, "add missing
version change"). The repo has no tags (`git ls-remote --tags` empty); the commit
was selected because `gradle.properties` reads `mod_version=9.0.4`,
`minecraft_version=1.21.1`, `neo_version=21.1.43` — the pack version. MIT; the
port stays local-only until the maintainer approves publishing (ARCHITECTURE §8).
Full evidence, command table and e2e sketch: `ports/_shared/upstream/crashutilities/FINDINGS.md`
(analysis scratch, deleted with the clone).

**Areas read:** `CrashUtils.java` (registration + aliases), `CommandUtils.java`,
`ServerConfig.java`, `ClearItemTask.java`, `ItemClearCommand.java`,
`PlayerCommands/{TeleportCommand,UnstuckCommand}.java`, `WorldUtils.java`,
`MemoryChecker.java`, every `CrashUtilCommands/**` command class, and
`DataStructures/{EntityData,TileEntityData,LocationData,LoadedChunkData,PlayerActivityHistory}.java`.

**What the mod does (9.0.4):** `/crashutilities` (alias `/cu`, permission level 2
for the whole tree) exposes server-ops inspection and cleanup: `tp`, `unstuck`,
`memoryCheck`, `callItemClear`, `help`, `chunks [byLocation|byTicket]`,
`activity`, `e entityData|find|remove …`, `blockentity entityData|find|delete`,
and `i read|remove|open|enderchest`. There is **no `/cu clearitems` and no
`/cu tps`**; `callItemClear` is the item-clear trigger, and profiling is
commented out (`CrashUtils.java:115`). `callItemClear` has no radius or
arguments: it counts item entities and, if the configured maximum (default
1000) is reached, warns at the configured seconds-remaining marks (`5,20` by
default), re-counts, and clears only if still above the maximum; it acts on the
overworld only because the shared next-tick queue always supplies the overworld
(`CrashUtils.java:198`). The `e remove items <name>` grammar is buggy (the name
lands in the `force` slot unless a dummy word precedes it), `unstuck` throws on
online players (unset `AtomicReference`), and `blockentity find` never reports
"ticking". These are recorded, not copied.

Skills: superpowers/using-superpowers,verification-before-completion; BeautifulRust/rust-best-practices

## Verification results

Validated on 2026-11-05 with the pin `c9d474dd9116e84c243f8992d75c11314df56f06`
(mixins `d9c83d7`), Rust 1.95.0, prepared 26.3 resources at
`/home/adlf/Desktop/horizon/.local/horizon-client/26.3`.

| Check | Command | Result |
|---|---|---|
| standalone format | `cargo fmt --all --check` | pass |
| standalone test | `cargo test --locked --offline` | `19 passed; 0 failed` |
| standalone clippy | `cargo clippy --all-targets --locked --offline -- -D warnings` | exit 0, no warnings |
| stage | `python3 tools/horizon.py stage --horizon <campaign>/horizon` | `cargo_exit: 0`, `stage_changed: true`, 221.8 s |
| check | `cargo check -p horizon-client --bin horizon-client --no-default-features` in `target/mixins/modded` | exit 0, `Finished dev profile` (2 m 14 s) |
| embedded test | `cargo test ... game::crashutilities::tests -- --nocapture` | `19 passed; 0 failed` (531 filtered), exit 0 |
| build | `cargo build --profile fast ...` | exit 0, `Finished fast profile` (12 m 54 s), `target/horizon-cargo/fast/horizon-client` 81,654,544 B |

The three build steps after `stage` were run with the same crate/bin/profile
flags as `tools/horizon.py` directly against the staged tree, because the
campaign build lock was saturated and its waiters were repeatedly killed by the
machine's OOM pressure; every command used `CARGO_INCREMENTAL=0
CARGO_BUILD_JOBS=2`. No warnings were emitted by the staged check/test/build.

### In-game (fail-capable)

`SOCK=/tmp/opencode/cu-e2e-pos.sock tools/e2e.sh` — exit 0:

```text
End items after waiting: 5 (cow: 1)
End items after countdown: 0 (cow: 1)
refused: still at 0.5 64.0 0.5 in minecraft:the_end
dimension after tp: minecraft:the_nether
position after tp: 10.5 70.0 10.5
Nether control items after the End clear: 3
position after unstuck: 10.5 72.0 10.5
PASS: callItemClear cleared the End drops after the countdown (cow and Nether control kept),
tp refused an unknown dimension and landed in the Nether, unstuck lifted the buried player
```

Phase table (recorded by the script):

```text
phase               | End items | Nether items | dimension          | position
before clear        |         5 |            3 | minecraft:the_end  | 0.5 64 0.5
after countdown     |         0 |            3 | minecraft:the_end  | 0.5 64 0.5
after refused tp    |         0 |            3 | minecraft:the_end  | 0.5 64.0 0.5
after tp the_nether |         0 |            3 | minecraft:the_nether | 10.5 70.0 10.5
after unstuck       |         0 |            3 | minecraft:the_nether | 10.5 72.0 10.5
```

The chat log also shows `5 Item Entities in World. Limit is set to 1`,
`ITEMCLEAR IN 2 SECONDS` and `5 Items cleared`; the five End drops are gone, the
cow control and the three Nether control drops remain.

`SOCK=/tmp/opencode/cu-e2e-cf.sock COUNTERFACTUAL=1 tools/e2e.sh` — exit 0:

```text
End items after waiting: 5 (cow: 1)
End items after cu help: 5 (cow: 1)
COUNTERFACTUAL PASS: cu help leaves the five drops in place
```

The two runs are the differential: the same setup, only the command differs
(`callItemClear` → 0 End drops, `cu help` → 5), so the clear assertion is
fail-capable.

Pin quirks the check had to account for:

- `ctl command` runs through the owner console and bypasses `perform_command`;
  the script uses `ctl chat "/cu ..."`.
- An `execute in the_nether run fill` at an unloaded chunk answers `That
  position is not loaded`; the script teleports the player into the Nether
  first (loading the chunk), builds the shelf, then seats the player on it.
- `NoGravity:1b` on item entities is effectively ignored; the shelves give the
  drops a floor.
- The Nether's bedrock ceiling at y=127 is outside the logical height, so the
  safe-spot scan stops at 128; without that cap `unstuck` put the player on top
  of the ceiling.
- Item entities in another level are not touched: `native_item_entities` is
  level-in-place only, which is also the control in the e2e (three Nether drops
  survive the End clear).


## Migration to the SDK format (0.2.0, 2026-11-18)

Horizon's mod-API merge (#16941, launcher ≥ 0.2.70; PR #17992 cleans up the old files) retired
the `.hnmod` container, and the registry closed every `.hnmod` submission on 2026-11-18 with one
reason. **0.2.0** is the same behaviour as one flat SDK `.hmod`, and this is its **first
publication** (the bundle was never submitted, so there is no closed PR to supersede).

Pins: SDK nightly **`0b14f8acfd97fa2c750e42795249dcc981178ca4`** (2026-11-18, `package_format` 6,
`content_api` "0.2"), mixins **`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`**, launcher 0.2.78, for
26.3. The pinned SDK is cached in-tree at `../_shared/sdk/0b14f8a/`; the build found its copy in
`./.horizon/sdk/` (gitignored, never packed).

### What moved, and where the retired tree is

| 0.1.0 path | Now | Evidence |
|---|---|---|
| `mixins/crashutilities/runtime.rs` | `src/runtime.rs`, **copied with `cp`, `cmp`-checked** (sha256 `777239b6…7fb1`) | `../_shared/evidence/crashutilities/retired-hnmod-0.1.0/mixins/crashutilities/runtime.rs` |
| `mixins/crashutilities/support.rs` (693 lines of glue) | `src/lib.rs`: the `Mod` struct, its state, one `impl Hooks` and the command/tick helpers | `retired-hnmod-0.1.0/mixins/crashutilities/support.rs` |
| 6 per-hook helper `.rs` files (`register`, `about`, `perform`, `tick`, `tick_entity_listened`, `tick_entity`) | one `Hooks` method each; **no per-hook files** | `retired-hnmod-0.1.0/mixins/crashutilities/*.rs` |
| `mixins/crashutilities/horizon-mixin.toml` (2 `[[module]]`, 6 `[[injection]]`) | `horizon-mod.toml` + `src/lib.rs`; there is no plan | `retired-hnmod-0.1.0/mixins/crashutilities/horizon-mixin.toml` |
| `compatibility.json`, `rust-toolchain.toml` | `[native]` in `horizon-mod.toml`; the launcher's toolchain builds | `retired-hnmod-0.1.0/` |
| `tools/horizon.py`, `tools/package.py`, `tools/test_stage.py`, `tools/test_template.py`, `tools/audit/`, `.github/workflows/ci.yml`, the old repo `AGENTS.md` | deleted: staging, `.hnmod` packaging and the plugin-injection audit belong to the retired format | `retired-hnmod-0.1.0/tools/`, `…/github/`, `…/AGENTS.md` |
| `Cargo.lock` | not kept: it is packed and changes the artifact (trap 5) | not kept |

There was **no `content/`** (the mod ships no blocks, items, models or recipes) and **no `.hnmod`
in the port** (the built bundle lived in the publish tree), so nothing has to move to the package
root and nothing is carried. **Kept and updated:** `tools/e2e.sh`, `notes.md`, `REPIN-AUDIT.md`,
`VALIDATION.md`, `LICENSE` (the template's copyright lines replaced by the upstream author's),
`README.md` (**rewritten** — it was still the Veinminer template's page), and `LICENSE-NOTICE.md`
(**added**; the package carries it).

### File map (0.2.0)

| Path | What it is |
|---|---|
| `horizon-mod.toml` | the only manifest and identity: `id = "crashutilities"`, `version = "0.2.0"`, `api = "0.2"`, `side = "both"`, `capabilities = ["registries"]`, `[native]` pinned to `0b14f8a`/`e59da90` |
| `Cargo.toml` | one crate, `edition = "2024"`; its only dependency is `horizon-mod-api` from `.horizon/sdk/` |
| `src/lib.rs` | the one `#[mod_api::horizon_mod] impl Hooks` (9 methods) and the glue behind them |
| `src/runtime.rs` | the pure rules (grammar, config, schedule, messages, safe-spot rule), **byte-identical**, 22 tests |
| `src/nbt_text.rs` | what the SDK does not export: vanilla's SNBT rendering and a custom name out of a text component, 8 tests |
| `LICENSE`, `LICENSE-NOTICE.md`, `README.md` | **inside** the package |
| `crashutilities.hmod` | the deliverable (32,356 B) |

### Helper → hook table (every injection, every module)

| 0.1.0 piece | 0.2.0 | Notes |
|---|---|---|
| `[[module]] runtime` (`runtime.rs`) | `pub mod runtime;` | an ordinary module; the file is unchanged |
| `[[module]] state` (`support.rs`) | the `Mod` struct in `src/lib.rs` | state is `Mutex<Option<State>>` + `Mutex<BTreeMap<…>>` on the mod instance, which the macro boxes once for the session (`Hooks: Send + Sync`) |
| `register_commands` (v1, HEAD) → `register.rs` | `Hooks::register_commands` → `usages()` | the same 8 usages per root at level 2, now also for the `entity` alias |
| `server_about_to_start` (v1, HEAD) → `about.rs` | `Hooks::server_about_to_start` | only resets the per-world state and the period now; the **file** moved to the SDK's config pair |
| — (the config file was `std::fs` + `native_config_dir`) | `Hooks::register_configs` + `Hooks::config_loading` + `Hooks::config_reloading` | `config/crashutilities.toml` unchanged: written with the defaults when missing, parsed in the Config phase, re-read on change |
| `perform_command` (v1, HEAD) → `perform.rs` | `Hooks::run_mod_command` | typed `CommandInvocation`: `command_line` renders it back to the canonical line and `runtime::parse` stays the only parser; `Flow::Cancel` = handled |
| `server_tick` (v1, HEAD) → `tick.rs` | `Hooks::server_tick` | the same `ServerTickEnd { world_running }` gate, the same order (teleports, countdown, periodic check) |
| `entity_tick_listened` (v1, HEAD) → `tick_entity_listened.rs` | `Hooks::entity_tick_listened` | `event.listened = true` |
| `entity_tick_pre` (v1, HEAD) → `tick_entity.rs` | `Hooks::entity_tick_pre` | tracks `(dimension, kind)` per id, now via `level.entities_in` + `EntityRef::discard` for the work |
| `native_feedback` / `native_broadcast` / `native_tell` | `Commands::feedback` / `Messages::broadcast` / `PlayerRef::tell` | the same lines, byte for byte |
| `native_run_command("execute in … run tp …")` | `EntityRef::teleport_to_level` | a real API replaced the console round-trip (behaviour change 2) |
| `native_item_entities` + `native_set_item_entity(empty)` | `LevelRef::entities_in` + `host.item_entity(..)` + `EntityRef::discard` | the count is the same; removal is the documented one |
| `native_entity` / `_nbt` / `_name` / `_position` / `remove_mob` | `host.entity` / `EntityRef::{nbt, position, discard}` | `e find` reads `CustomName` out of the compound (trap 6) |
| `game.res.mob_types().get(kind).category == "monster"` | `EntityRef::classification == MobCategory::Monster` | `hostile` |
| `native_server_block` + `res.facts()` (`full_collision`, `fluid`) | `LevelRef::block_state` + `block_shape(Collision)` + `fluid_height` | behaviour change 4 |
| `native_config_dir` + `std::fs` | `register_configs`/`config_loading` | no path, no `std::fs` in the port at all |
| `log::warn!` diagnostics | dropped | a port may not add a crate and the SDK exports no logger (trap 8) |

**Gap with no home:** none. Every 0.1.0 injection is a typed hook or a `Registrar`-free declaration
above; the one helper with no SDK counterpart is the SNBT printer, which is the port's own
`src/nbt_text.rs` (vanilla's `StringTagVisitor` rules, not an API the SDK lost).

### Behaviour changes with the format (deliberate, and why)

1. **The command literals are lowercase.** The dispatcher parses before a mod is asked, and its
   literals cannot carry capitals, so the prompt spellings are `callitemclear` and `entitydata`
   (0.1.0's raw-line hook accepted `callItemClear`/`entityData` because it saw the line before
   the tree). `runtime::parse` still accepts both spellings, and the aliases `e`/`entities`/
   `entity` are all registered.
2. **The self-teleports use `EntityRef::teleport_to_level`.** 0.1.0 queued an
   `execute in <dim> run tp …` console line because no position-write API existed; the SDK has
   one (it arrives after the current tick, as `/tp` does). The messages are unchanged, and no
   console line appears in the log.
3. **The config file is the game's, not the port's.** Same path and keys; `register_configs`
   writes the defaults when the file is missing and a world's `serverconfig/` copy wins when
   present. **Config reload now works** (recorded as a 0.1.0 gap): a changed file is re-read and
   the check period restarts, as upstream restarts its task.
4. **The safe-spot scan asks the state's collision shape**, not a "full cube" fact: a slab, a
   pane or a fence now counts as solid, so `unstuck` can no longer place a player inside one.
5. **The level comes from the invocation.** `execute in <dim> run cu e remove items` acts on that
   level; a plain command acts on the caller's, which is what 0.1.0 read.
6. **The console and command blocks can run the level-wide commands** (help, `e …`,
   `callitemclear`), which 0.1.0's player-only hook could not. The two self-teleports answer
   `Run this command as a player: it moves the one who typed it`, a line with no 0.1.0 original.
7. **No log lines.** Config parse warnings are dropped instead of logged.

`## Upstream defects fixed`: none found in this migration. The 0.1.0 records stand (the
`e remove items <name>` grammar and `unstuck`'s NPE are not reproduced); nothing new was proved
from the artefact, so nothing new was fixed.

### The ladder (all inside one build slot, `BUILD_LOCAL=1`, `CARGO_INCREMENTAL=0`, no `--target-dir`)

| Step | Command | Result |
|---|---|---|
| runtime first | `cargo test --offline` with only `pub mod runtime;` | **22 passed**, 0 failed — the file is green before any glue exists |
| glue red | `src/nbt_text.rs` written test-first with `todo!()` | **7 failed** (`not yet implemented`), 22 runtime tests green |
| tests | `cargo test --offline` | **30 passed**, 0 failed (22 `runtime::`, 8 `nbt_text::`) — `evidence/crashutilities/sdk-test.log` |
| lints | `cargo clippy --all-targets -- -D warnings` | exit 0, **0 warnings** — `sdk-clippy.log` |
| format | `cargo fmt --check` (**not** `--all`: that checks the fetched SDK) | clean — `sdk-fmt.log`; `cmp` + sha256 after `cargo fmt` prove `src/runtime.rs` was not rewritten |
| package | `rm -f Cargo.lock && cargo horizon-mod build` | `SDK 0b14f8a … in ./.horizon/sdk`, `Built ./target/horizon-mod/crashutilities.hmod` — `sdk-build.log` |
| second build | the same again | **byte-identical**: 32,356 B, sha256 `962a5cb5…d0c2` — `sdk-build-second.log` |
| registry check | `cargo horizon-mod check crashutilities.hmod` | see below, **EXIT 0** — `sdk-check.log`, `sdk-check-json.log` |
| fits the pinned build | `cargo horizon-mod fits crashutilities.hmod --build nightly` | `Crash Utilities:` / `0b14f8a  made for`, **EXIT 0** — `sdk-fits.log` |
| runtime untouched | `unzip -p crashutilities.hmod src/runtime.rs \| sha256sum` | `777239b6…7fb1` = the retired file, byte for byte |
| entries | `unzip -l crashutilities.hmod` | **9 entries** — `sdk-entries.log` |

`check` output:

```
crashutilities 0.2.0 (native-mod, format native-1/0b14f8acfd97fa2c750e42795249dcc981178ca4/e59da9094f0c2fdda6c627fe9eff22dec6a906f0, for 26.3)
  32356 bytes, SHA-256 962a5cb5b7f939e5eaf7ba0b8a5755adec8a30aaf139fd0aeac6a1ae43bbd0c2, unsigned
  native source: unsandboxed; not executed by the registry check. Compile and test against the exact pinned Horizon and Mixins revisions before review.
```

The archive: `horizon-mod.toml`, `Cargo.toml`, `LICENSE`, `LICENSE-NOTICE.md`, `README.md`,
`src/lib.rs`, `src/nbt_text.rs`, `src/runtime.rs`, `uses.json` — **no `Cargo.lock`**, no
`assets/`/`data/` (nothing is carried), and `LICENSE` + `LICENSE-NOTICE.md` are inside.

`uses.json` (in the package) is the migration's summary: **247 surface entries** — the nine hooks
this mod implements (`register_configs`, `config_loading`, `config_reloading`,
`register_commands`, `run_mod_command`, `server_tick`, `server_about_to_start`, `entity_tick_pre`,
`entity_tick_listened`) with their event fields, 22 methods (`Hooks::*`, `Commands::feedback`,
`Commands::run_command`, `Messages::broadcast`, the `Host` services the commands read through),
56 handles (`EntityRef::{nbt,position,classification,discard,teleport_to_level,name,id}`,
`LevelRef::{entities_in,block_state,block_shape,fluid_height}`, `PlayerRef::{tell,dimension,name}`,
`Command::{new,op}`, `Config::{new,file}`, `Tag::*`), one capability (`registries`), one macro,
12 traits and 127 types.

### Traps this migration hit (the next port must know)

1. **`build-slot.sh run` forwards `test`/`build`/`check` to the second machine**, whose synced copy
   leaves out the gitignored `.horizon/sdk/` — the first attempt died on
   `cd: ports/crashutilities: No such file or directory`. Use `BUILD_LOCAL=1` for the SDK ladder;
   the slot is then a local guard, not a driver.
2. **Write evidence logs to `ports/_shared/evidence/<id>/`, not `/tmp`.** The first test run's
   `tee` failed with `No space left on device` (the shared `/tmp` tmpfs was 97 % full), so that
   log had to be taken from the console. Never delete another job's scratch to make room.
3. **`cargo fmt` rewrites every file in the crate, including `src/runtime.rs`.** Here it left the
   runtime byte-identical (proved with `cmp` + sha256 immediately after), but always check: a
   formatted runtime breaks the campaign's rule, and `--check` alone does not tell you which file
   it would rewrite.
4. **A command reaches a mod only after the dispatcher parsed it**, so `perform_command`'s
   raw-line freedom is gone: literals are lowercase (behaviour change 1) and an unregistered
   spelling is refused *before* the mod is asked. Anything the handler accepted but the tree did
   not (`entityData`, `callItemClear`) now needs a registered lowercase literal.
5. **A literal and an argument may be siblings** (`e remove items` vs `e remove <type:word>`), which
   is ambiguous in Brigadier and cannot be resolved by counting arguments. Rendering the *parsed*
   invocation back into a line makes both routes land on the same `runtime::parse` result
   (`items` is checked before the kind), so the ambiguity is harmless — do not branch on
   `invocation.arguments` alone.
6. **`EntityRef::name` is the display name**, not the custom one: it falls back to the type's name,
   so `e find sheep` would list every sheep. Read `CustomName` from `EntityRef::nbt`, and note the
   SDK exports **no SNBT printer** (`to_snbt`/`parse_snbt` are absent): `{:?}` of a `Tag` is Rust
   syntax, not vanilla's, so `src/nbt_text.rs` carries vanilla's `StringTagVisitor` rules,
   including Java's `Float.toString`/`Double.toString` text (`1.0E-4d`, `NaNd`, `-0.0d`).
7. **`JavaString` is not exported**, so a compound lookup by `&str` cannot use `BTreeMap::get`:
   `compound_get` compares the key's UTF-16 units (`JavaString.0`).
8. **No logger.** The SDK exports none and a port may not add the `log` crate, so the 0.1.0
   `log::warn!` lines (config parse warnings, write failures) are gone. The config's own comments
   carry the defaults instead.
9. **`server_about_to_start` is no longer the config moment.** The config is a declaration now:
   `register_configs` (Config phase) writes the defaults, `config_loading`/`config_reloading`
   hand the text over, and `server_about_to_start` only resets per-world state. Reading the file
   in `server_about_to_start` would need the `ConfigFiles` service in the World phase and would
   miss a world's `serverconfig/` copy.
10. **`Config::new(id, kind, default)` names the file `<id>-<kind>.toml`.** `.file("crashutilities.toml")`
    keeps 0.1.0's path; a `Server` kind also looks in a world's `serverconfig/` first.
11. **The package packs `README.md` and every root `LICENSE*`**, not `notes.md`, `VALIDATION.md`,
    `FINDINGS.md` or `AGENTS.md`. The 0.1.0 README was the Veinminer template's page (it tells the
    reader to run `tools/horizon.py`), so it was rewritten before the build; check `unzip -l`
    rather than assuming.
12. **`check --json` reports `side: null` and `capabilities: []` for every port** (enderstorage and
    naturesaura report the same), because it does not echo the manifest. The manifest's
    `side = "both"` and `capabilities = ["registries"]` are packed verbatim — do not "fix" them.
13. **Rust 1.97.0 compiles the crate although `sdk.json` declares 1.99.1** (as the other
    migrations did). There is deliberately no `rust-toolchain.toml`: the launcher's toolchain and
    the pinned SDK decide.

### Gaps after the migration

Everything in §Gaps above still stands (`e remove regex`, `blockentity *`, `i *`, `memoryCheck`,
`chunks *`, `tp <player>`, `unstuck <name>`, English help text). Closed by the format: the config
reload. Added by it: nothing.

- **No 0.2.0 in-game run.** `tools/e2e.sh` now needs a **launcher-built** game
  (`horizon-launcher native-build . --instance <i> --trust-native-code`, `GAME=`, optional
  `CONTROL_GAME=`, `SELFTEST=1` for the run that must fail), and `horizon-launcher` is not
  installed in this environment. The 0.1.0 transcripts in `../_shared/evidence/crashutilities/`
  remain the behaviour's evidence for a `runtime.rs` that did not change, and the migration
  changed only the transport. Claiming `ported` needs that run.
- **`e remove items` and `e remove minecraft:item` still both route through the item helper**
  (they did in 0.1.0); a modded item entity from another rename is not a separate kind here.

Skills: superpowers/using-superpowers, brainstorming, writing-plans, test-driven-development, systematic-debugging, verification-before-completion; BeautifulRust/rust-best-practices

### Changelog for the submission (first publication)

> **First publication** — `crashutilities` 0.2.0, the flat SDK package format (`api = "0.2"`) that
> replaces the retired `.hnmod` container (Horizon's mod-API merge; launcher ≥ 0.2.70). It pins
> nightly `0b14f8acfd97fa2c750e42795249dcc981178ca4` and mixins
> `e59da9094f0c2fdda6c627fe9eff22dec6a906f0` for 26.3. Behaviour is the same slice: `/cu` and
> `/crashutilities` (level 2) for `e remove items|hostile|<type>`, `e entityData`, `e find`,
> `callItemClear` (the configured countdown, `config/crashutilities.toml`), `tp`, `unstuck` and
> `help`. What changed for `api = "0.2"`: the commands are registered in the server's own tree and
> answered through the typed `run_mod_command`, so the two mixed-case names are spelled
> `callitemclear` and `entitydata` at the prompt; the teleports use the SDK's
> `EntityRef::teleport_to_level` instead of a queued console line; the config is declared through
> `register_configs`/`config_loading` and now **reloads** when the file changes; `unstuck` asks the
> block's collision shape, so it never places you inside a slab. `src/runtime.rs` is byte-identical
> to the 0.1.0 file (sha256 `777239b6…7fb1`), so the rules and every message are unchanged.
> `tools/e2e.sh` now drives a launcher-built game and has not been re-run here.

## Review fixes (2026-11-18, PR #1255)

The reviewer found the entity-tick hook retained one table entry per distinct entity id with no
pruning or reset, so routine player-driven entity churn grew memory and slowed `/cu e` over long
uptimes.

- **Fix.** `entity_leave_level` forgets the id the moment it is removed (despawn, merge, pickup,
  kill, portal, chunk unload); `level_unload` forgets that dimension; `world_lifecycle`
  (open-failed/close-final/close-failed) and `server_started` reset the table. The ids are read
  under the table's lock and `discard` runs unlocked — a removal fires `entity_leave_level`, which
  locks the same table, and holding it there deadlocked the server thread (the in-game run caught
  it before this was recorded).
- **Also fixed.** The `remove items` literal shadowed the `<type:word>` argument in the merged
  tree, so `/cu e remove sheep` was accepted and silently dropped; a single `remove <type:word>`
  usage handles `items` as a value (`runtime::parse` maps it to `RemoveItems`).
- **Tests.** `a_despawned_entity_is_forgotten`, `a_level_unload_forgets_only_that_dimension`,
  `a_world_start_or_close_resets_the_table`.
- **Entry findings (not the package):** `kind = "mod"` → the native-mod kind, and the upstream link
  `https://github.com/Darkere/CrashUtilities` belong to `mods/crashutilities.toml` (orchestrator).
- **In-game.** The full scenario passes, including `/cu e remove sheep` (the deadlock case) and the
  remove/dispatch fix; evidence `../_shared/evidence/crashutilities-e2e/e2e-launcher.log`
  (`PASS` + `EXIT:0`) and `e2e-launcher-control.log` (`EXIT:1`); checker green.
- **Package.** `crashutilities.hmod`, **0.2.1**, 33,996 B, sha256
  `bf9b6ca6faaac51aeac4860ec0f6d2fd47150e1dbb8dd6468a845c068f8ed858`; two builds byte-identical,
  `check` and `fits --build 0b14f8a` exit 0.

Skills: superpowers/using-superpowers, brainstorming, writing-plans, test-driven-development, systematic-debugging, verification-before-completion; BeautifulRust/rust-best-practices, rust-port, rust-review

## Recut 0.2.2 at pin 7ec3f5b (2026-12-15)

Re-cut from the frozen 0.2.1 package (33,996 B, sha256
`bf9b6ca6faaac51aeac4860ec0f6d2fd47150e1dbb8dd6468a845c068f8ed858`, pin
`0b14f8acfd97fa2c750e42795249dcc981178ca4`) to campaign pin Horizon
`7ec3f5b46c2cd06bff377e8080bffef3e7edff19` + mixins
`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`, launcher 0.2.109. This crosses
two retired pins: `0b14f8a` -> `11cd443` (never built) -> `7ec3f5b`.
Audit log: `ports/_shared/evidence/crashutilities-recut7ec3f5b/audit.log`
(copy in `ports/_shared/evidence/crashutilities/repin-7ec3f5b/audit.log`).

### Repin audit verdicts (per surface, frozen `uses.json` vs 7ec3f5b `surface.json`)

- Frozen package carries 273 used surface entries: capability 1, handle 56,
  hook 33, macro 1, method 26, part 4, trait 12, type 140.
- All 273 are **present with identical hashes at `0b14f8a`, at `11cd443`,
  and at `7ec3f5b`** (0 missing, 0 changed at every pin), so no used
  signature changed on either hop.
- `7ec3f5b` `sdk.json` declares `surface.source = "breaking"` with 809
  cumulative changes since `f1bb66f`. The intersect with this port's used
  ids is `trait:ClientHost`, `trait:Host`, `trait:ServerHost`,
  `type:Block`, `type:Command` — all additive members only:
  - `type:Block`: used fields `id`/`item`/`template` present-identical; the
    port constructs no `Block` (no content registration). New field
    `Block.scaffolding_collision` (7ec3f5b) and `Block.attachment_direction`
    (already 11cd443) are never set or read. Not touched.
  - `type:Command`: used handles `Command::new`/`Command::op` and fields
    `level`/`usage` present-identical; new `Command.denied` member and
    `denied_message`/`with_node` handles are additive and unused. Not touched.
  - `trait:Host`/`ServerHost`/`ClientHost`: hashes identical at all three
    pins; added methods are additive. Not touched.
- Enumerated breaking subset — **none used, none touched**:
  `entity_inside` (both-sides), `living_breathe` `[air, max]`,
  `server_list_ping` `address` (v2), `GeneralEntityCategory` variants,
  `SceneBlock.light`, `SpecialModelPart.item_transform`, `PoseOp` Rotate,
  `DatapackField`/`DatapackValue`. The port implements none of these hooks
  or types.
- Verdict: no irreconcilable surface, no `blocked(<symbol>)`.
- Registry main (GitLab API, project 89912220, `mods/crashutilities.toml`):
  sole version 0.2.1 at the frozen sha, owners `[AdLf0208]`, kind
  `native-mod`, licence MIT. Bump target 0.2.2 unused; this is an Update.

### Adaptations (minimal, recorded deviations)

- Product code: **none**. `src/runtime.rs` (sha256 `777239b65576...7fb1`),
  `src/lib.rs` and `src/nbt_text.rs` are byte-unchanged; runtime carry-over
  is total. Only `horizon-mod.toml` (`version` 0.2.1 -> 0.2.2, `[native]
  horizon` `0b14f8a...` -> `7ec3f5b46c...`) and `Cargo.toml` (`version`
  0.2.2) changed. Mixins pin unchanged.
- `.horizon/sdk` restaged from `ports/_shared/sdk/7ec3f5b/` (channel
  `api-source.tar.xz` into `api/`, plus its `sdk.json`/`surface.json` and
  the full pin in `build`).
- Harness only (not packed): `tools/e2e.sh` CTL default folder
  `horizon-11cd443` -> `horizon-7ec3f5b`. Behaviour and assertions untouched.
- Launcher route: forwarded launcher build logged EXIT:7 (remote Nightly
  not 7ec3f5b, no MC install; `launcher-build-forwarded*.log`), then the
  pin-built launcher override scoped-local built
  `native-7ec3f5b-c7788df3efc7` carrying crashutilities 0.2.2
  (`launcher-build-local.log`). Queue at that choice: local 5/5 running,
  15 waiting; compile steps were forwarded throughout (Tier R).

### Ladder (forwarded first, `BUILD_LOCAL` unset, bare PATH)

| step | result | log (`repin-7ec3f5b/`) |
|---|---|---|
| unit | **33 passed**, 0 failed (22 runtime + 8 nbt_text + 3 glue) | `sdk-test.log` |
| clippy | exit 0, 0 warnings (`-D warnings`) | `sdk-clippy.log` |
| fmt | `cargo fmt -- --check` exit 0 | `sdk-fmt.log` |
| build x2 | byte-identical, cmp clean | `sdk-build1.log`, `sdk-build2.log` |
| check | 0.2.2 `native-1/7ec3f5b.../e59da909...`, exit 0 | `sdk-check.log` |
| fits | `7ec3f5b  made for` (full pin), exit 0 | `sdk-fits.log` |
| verify-sdk-package | 1/1 verified, exit 0 | `verify-sdk-package-final.log` |

Package: **0.2.2, 34,110 B, sha256
`b5ed713c9abd050b1a18c1ddb66fc9a90cbde5f05c2162bdba932019184ad556`**, 9 entries,
new `uses.json` 277 entries made for `7ec3f5b46c...`. Before: 0.2.1,
33,996 B, `bf9b6ca6...858`.

### In-game re-proof on the new bytes (full existing scenario)

Scenario legs were stated in the audit log before running (derived from
this file's tail and `tools/e2e.sh`). All parsed exact, none weakened:

- **Default** (`e2e-default.log`): PASS + EXIT:0 —
  `cu e entitydata sheep` printed `minecraft:sheep` + `Flossy`;
  `cu e find Flossy` printed `name "Flossy"`;
  `cu e find Nobody` printed `No entities matching Nobody found`;
  `cu e remove sheep` printed `Removed 1 Entities` (sheep 0, cow 1, items 5);
  `cu callitemclear` printed `5 Item Entities in World. Limit is set to 1`,
  `ITEMCLEAR IN 2 SECONDS`, then `5 Items cleared` (End items 0, cow 1);
  `cu tp nowhere 0 70 0` printed `Unknown dimension nowhere` and moved nobody
  (still `0.5 64.0 0.5` in `minecraft:the_end`);
  `cu tp the_nether 10 70 10` landed in `minecraft:the_nether` at
  `10.0 70.0 10.0` with the 3 Nether control drops kept;
  `cu unstuck` printed the safe-spot message at `10 72 10`, player at
  `10.5 72.0 10.5`. The same log's CONTROL_GAME leg: the identical
  `cu callitemclear` on a package-less game left all 5 drops (5 -> 5).
- **COUNTERFACTUAL=1** (`e2e-counterfactual.log`): COUNTERFACTUAL PASS +
  EXIT:0 — `cu help` left items 5, cow 1, sheep 1.
- **SELFTEST=1** (`e2e-selftest.log`): FAIL + EXIT:1 — inverted expectation
  `0 End item entities remain, expected 5` at the countdown assertion.
- Vision: no screenshot claimed (headless scenario, no rendered output).

Coverage: unchanged behaviour, re-proven in full above. The deferred rows
in §Gaps are unchanged (no scope growth in a recut).

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.2

Re-cut at Horizon 7ec3f5b (mixins e59da909, launcher 0.2.109) from the frozen
0b14f8a pin. No behaviour change: all 273 used surface ids are present with
identical hashes at the new pin, src/runtime.rs is byte-identical, and the
full in-game scenario (entitydata/find/remove, callitemclear countdown, tp
refusal and cross-dimension tp, unstuck) plus its counterfactual, selftest
and no-package control pass on the new bytes.

## Next slice

`cu chunks byLocation` — the `chunks *` gap line in §Gaps above. At
7ec3f5b the `chunk_load`/`chunk_unload` hooks (with `dimension`/`chunk`
fields) and `Hooks::chunk_load`/`chunk_unload` methods are present in
`surface.json`, so the loaded-chunk set can be tracked per dimension the
same way `entity_tick_pre` tracks entities (prune on unload, reset on world
lifecycle). Why it fits: server-only/logic tier, same tracked-table pattern
already in `src/lib.rs`, closes a named gap with no new API risk
(`chunks byTicket` stays behind its own gate). In-game assertion: stand in
The End at a known chunk, `ctl chat "/cu chunks bylocation"`, parse the
reply and assert the chunk containing the player is listed (and first, by
distance); a far unloaded chunk must not appear; `SELFTEST=1` inverts the
first-entry expectation and must FAIL with EXIT:1.

## Chunks byLocation (0.2.3, 2026-12-15)

Gate log: `ports/_shared/evidence/crashutilities-chunksbylocation/gate.log`
(copy in `ports/_shared/evidence/crashutilities/repin-7ec3f5b/gate.log`).

Upstream semantics (9.0.4 @ `8ac8a963`): `LoadedChunksCommand.java:22-33`
registers `chunks [dim]`, `chunks byLocation <loc>`, `chunks byTicket <tic>`;
scope is the named dimension or **all** levels
(`WorldUtils.java:42-56`). `LoadedChunkData.java:49-113` classifies each chunk
holder by location type (`PRIMED`, the LevelChunk full-status string, or
`FULL`/`PARTIALLYGENERATED`) and by ticket type. `byLocation` replies
`Chunks with LocationType <word>` then one clickable `ChunkPos` line per match
(`:125-139`, HashSet order — no distance ordering); `byTicket` replies
`Chunks with <word> Ticket` (`:141-146`). Plain `chunks` prints per-type counts
(`:115-123`).

Pin surface at `7ec3f5b`: `chunk_load` v1 listen (server) carries
`dimension: &str`, `chunk: [i32; 2]`, `new: bool`; `chunk_unload` carries
`dimension` + `chunk` (`ChunkLoadEvent`/`ChunkUnloadEvent`; hook docs in the
SDK's `hooks/chunk_load.rs`/`chunk_unload.rs`). No status word and no ticket
ride on either event. The doc's caveat that spawn chunks load **before**
`server_started` is load-bearing: the chunk table is reset in
`server_about_to_start`, `level_unload` (per dimension) and `world_lifecycle`
close/open-failed, but deliberately **not** at `server_started`. Also present
but unused this slice: `LevelRef::loaded_chunks`, `ChunkRef::full_status`
(`FullChunkStatus`), `ChunkRef::tickets`.

Implemented (recorded deviation from upstream, the campaign's substitute
shape): `cu chunks bylocation` (both roots, level 2, lowercase literal like
`callitemclear`) lists the invocation dimension's tracked loaded chunks
nearest-first — header `Chunks in <dimension>: <total> loaded, showing nearest
<n>`, then `<x>, <z>` lines, capped at the nearest 64 — in one joined reply
message. Tracking mirrors the entity table: `chunk_load` marks,
`chunk_unload` prunes, per dimension, in the pure `runtime::ChunkTable`
(`src/runtime.rs` sha256 `6ab49aead13cffa6fe1b0bd81fb339b7e59a768ecb415ea6069b10a9538b18f7`).
The reply is computed at the next server tick via a queued `Pending` (the
`unstuck` pattern: positions read at tick time). `byLocation <loc>`, plain
`chunks` counts and `byTicket` stay unimplemented (`Action::Usage` for any
other `chunks` form reaching the handler; the dispatcher never routes
`byticket` at all).

### Harness findings this slice (measured, kept)

- `ctl messages` returns chat **newest-first**: the first `Chunks in` header
  block in the captured text is the latest reply. Absence assertions must run
  on that first block, not the whole window (earlier replies sit behind it).
- A 65-line per-line feedback burst once presented as header-only under the
  old chronological parse; the reply is now one joined multiline message
  (`runtime::chunks_reply`), which parses correctly under either order.
- HELP grew to 11 lines, pushing `Crash Utilities:` out of a newest-10 capture
  in the counterfactual leg; that capture is now newest-30 (assertion text
  unchanged).

### Ladder (forwarded first, `BUILD_LOCAL` unset)

| step | result | log (`repin-7ec3f5b/`) |
|---|---|---|
| unit | **39 passed**, 0 failed (33 baseline intact + 6 chunk) | `sdk-test.log` (red: `sdk-test-red{,2}.log` in chunksbylocation evidence) |
| clippy | exit 0, 0 warnings | `sdk-clippy.log` |
| fmt | `cargo fmt -- --check` exit 0 | `sdk-fmt.log` |
| build x2 | byte-identical, cmp clean | `sdk-build1.log`, `sdk-build2.log` |
| check | 0.2.3 `native-1/7ec3f5b.../e59da909...`, exit 0 | `sdk-check.log` |
| fits | `7ec3f5b  made for`, exit 0 | `sdk-fits.log` |
| verify-sdk-package | 1/1 verified, exit 0 | `verify-sdk-package-final.log` |

Launcher: forwarded attempts EXIT:7 (remote Nightly not 7ec3f5b, no MC
install; `launcher-build-forwarded.log`); scoped-local pin-built override
built `native-7ec3f5b-569672f18059` with crashutilities 0.2.3
(`launcher-build-local.log`). Local queue was saturated (5/5, 16-18 waiting)
at every scoped-local choice.

Package: **0.2.3, 37,582 B, sha256
`e6eb3eecc5d9b0e8e2235e5768b37b4824fd394a53ee8fb9bf4ec72c70bb3ca5`**, 9 entries
(after: 0.2.2 was 34,110 B `b5ed713c...d556` at the same pin).
Registry: `0.2.3` verified unused on main (GitLab API read in gate log
addendum: main still lists only 0.2.1 there; 0.2.2 rides its retained MR).

### In-game proof on the new bytes (full scenario, same run)

- **Default** (`e2e-default.log`): PASS + EXIT:0 — pre-existing legs exact
  (entitydata/find/remove on the named sheep; callitemclear countdown 5→0,
  cow and Nether controls kept; `Unknown dimension nowhere` refusal unmoved;
  tp to the_nether `10.0 70.0 10.0`; unstuck `10 72 10`), plus chunks:
  End header `Chunks in minecraft:the_end: 841 loaded, showing nearest 64`,
  first `0, 0` (then `-1, 0`, `0, -1`), far chunk `500, 500` absent; Nether
  first `0, 0`; after a 100-chunk hop (player confirmed at block
  `1600.3, 1600.3`) first `100, 100` with `0, 0` absent from the latest reply
  block; back in the End first `0, 0` with the Nether-only `100, 100` absent
  (per-dimension isolation). CONTROL_GAME differential in the same log:
  callitemclear 5→5 and no `Chunks in` reply without the package.
  Attempt logs kept: `e2e-default-attempt{1..5}-*.log` (parse/window/settle
  diagnoses above; assertions never weakened).
- **COUNTERFACTUAL=1**: COUNTERFACTUAL PASS + EXIT:0 (help window attempt1
  kept). **SELFTEST=1**: FAIL + EXIT:1 — `chunks first chunk: expected 999, 999,
  observed '0, 0' (header: Chunks in minecraft:the_end: 841 loaded, showing
  nearest 64)`.
- Vision: no screenshot claimed (headless scenario).

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.3

Adds /cu chunks bylocation (both roots, level 2): lists the loaded chunks of
your level nearest-first from chunk_load/chunk_unload tracking, so the chunk
you stand in is first and unloaded chunks are gone. Upstream's status-word
filter, the plain chunks counts and byTicket are not implemented (the tracked
events carry no chunk status or ticket); a live loaded_chunks/full_status/
tickets form is recorded as the next candidate. All previous commands
(entity remove/entityData/find, callItemClear, tp, unstuck, help) unchanged
and re-proven in game on the new bytes.

## Next slice

Faithful chunks forms via live enumeration — gate the `LevelRef::loaded_chunks`
+ `ChunkRef::full_status`/`ChunkRef::tickets` mapping first (log the exact
`FullChunkStatus` variant names and `ChunkTicket.kind` strings at the pin
against upstream's location-type words: `PRIMED`, `FULL`,
`PARTIALLYGENERATED`, full-status strings, `LoadedChunkData.java:59-89`, and
ticket type names `:94-109`). If a name mapping is honest, implement
`cu chunks bylocation <loc>` (status filter, upstream header form) and treat
`byTicket` as its own gated step; in-game assertion: from a known chunk,
`ctl chat "/cu chunks bylocation FULL"` (or the measured status word for a
ticking chunk) returns the header plus that chunk's exact `x, z` line and no
line for a chunk known to be in another status, with SELFTEST=1 inverting the
expected word to FAIL EXIT:1 naming the observed header. If the mapping is
not honest, close as `blocked(fullstatus-name-mapping)` with the measured
variant list. Why it fits: server-only/logic tier, same command family, and
it retires the substitute's deviation with data already at the pin.

## Faithful chunks byLocation <loc> (0.2.4, 2026-12-15)

Gate log: `ports/_shared/evidence/crashutilities-chunksfaithful/gate.log`
(copy in `repin-7ec3f5b/gate.log`). Upstream forms and the landed substitute
are cited there with file+line; the mapping measured at pin `7ec3f5b`:

| Upstream word (source) | Pin source (measured) | Verdict |
|---|---|---|
| `FULL` (LevelChunk full status, `LoadedChunkData.java:70`) | `FullChunkStatus::Full`, loading level 33 (`native_level_refs.rs:470-477`) | honest 1:1 |
| `BLOCK_TICKING` (`:70`) | `FullChunkStatus::BlockTicking`, level 32 | honest 1:1 |
| `ENTITY_TICKING` (`:70`) | `FullChunkStatus::EntityTicking`, level ≤31 | honest 1:1 |
| `INACCESSIBLE` (`:70`) | `FullChunkStatus::Inaccessible`, level >33 | honest 1:1 |
| `PRIMED` (chunk == null, `:59`) | holder-only positions absent from `LevelRef::loaded_chunks` (resident-chunk keys only, `native_level_refs.rs:390`); `full_status` None when not loaded | not observable: accepted word, header-only |
| `PARTIALLYGENERATED` (ProtoChunk, `:83`) | `ChunkRef::status`: "Proto chunks are not exposed"; `ChunkStatus` has only `Full` | not observable: accepted word, header-only |
| any other word | upstream header-only (`:127-130`) | honest (header-only) |

Implemented minimal subset: `cu chunks bylocation <loc:word>` (both roots,
level 2) over live chunks of the caller's level (`PlayerRef::level` →
`LevelRef::loaded_chunks` → per-chunk `full_status` word mapped in glue),
filtered by exact case-sensitive word in pure `runtime` rules
(`chunks_with_location`, `location_reply`: upstream header
`Chunks with LocationType <loc>` + `<x>, <z>` lines, header-only when empty),
answered at server tick via the same queued `Pending` as the substitute.
Deviations: per-line clickable tp links upstream (`:137`) are not reproduced
(single joined literal); order is pin `(x, z)` (upstream HashSet order is
unspecified); scope is the caller's level (upstream dim arg / all levels not
implemented). The 0.2.3 no-arg substitute **stays** alongside (published,
proven; `runtime::parse` distinguishes by argument presence). `byTicket`
NOT implemented (separately gated on ticket-name mapping); plain
`cu chunks` counts NOT implemented (out of scope, stated).

### Ladder (forwarded first; released launcher primary for game build)

| step | result | log (`repin-7ec3f5b/`) |
|---|---|---|
| unit | **41 passed**, 0 failed (39 baseline + 2 faithful) | `sdk-test.log` (red in evidence/crashutilities-chunksfaithful/sdk-test-red.log) |
| clippy | exit 0, 0 warnings | `sdk-clippy.log` |
| fmt | exit 0 | `sdk-fmt.log` |
| build x2 | byte-identical, cmp clean | `sdk-build1.log`, `sdk-build2.log` |
| check | 0.2.4 `native-1/7ec3f5b.../e59da909...`, exit 0 | `sdk-check.log` |
| fits | `7ec3f5b  made for`, exit 0 | `sdk-fits.log` |
| verify-sdk-package | 1/1 verified, exit 0 | `verify-sdk-package-final.log` |

Launcher per exact leg: forwarded attempt EXIT:7 (remote Nightly not
7ec3f5b/no MC install, `launcher-build-forwarded.log`); local **released
0.2.110** build (no override) succeeded — `native-7ec3f5b-0d637b57cbe0`
carrying 0.2.4 (`launcher-build-released-local.log`). Pin-built override was
not needed and not used.

Package: **0.2.4, 38,984 B, sha256
`92084f4893733d8ca443435ad0041e3f65cb8cdddfad014417936b012feb1030`**, 9 entries
(after: 0.2.3 was 37,582 B `e6eb3eec...b3ca5`). `runtime.rs` sha256
`5392d38df0a0141d5d8226c41aabf786827fcdfe7606b43f21169ebf4649f4c2`.
Registry: 0.2.4 verified unused on main (GitLab API in gate log; main lists
only 0.2.1, 0.2.2/0.2.3 ride retained MRs).

### In-game proof on the new bytes (full scenario, same run)

- **Default** (`e2e-default.log`): PASS + EXIT:0 — substitute legs exact
  (End 841 header, first `0, 0`, `500, 500` absent; Nether `0, 0`; hop first
  `100, 100` with `0, 0` gone; back-End isolation), faithful legs:
  `cu chunks bylocation ENTITY_TICKING` → header
  `Chunks with LocationType ENTITY_TICKING`, census **689** lines, player
  chunk `0, 0` present; `cu chunks bylocation FULL` → header
  `Chunks with LocationType FULL`, census **112** lines, player chunk
  `0, 0` absent (other-status exclusion). Pre-existing legs exact
  (entitydata/find/remove, callitemclear 5→0, tp refusal, tp Nether,
  unstuck); CONTROL_GAME: no `Chunks in` and no `Chunks with LocationType`
  reply without the package.
- **COUNTERFACTUAL=1**: PASS + EXIT:0. **SELFTEST=1**: FAIL + EXIT:1 —
  `faithful header: expected 'Chunks with LocationType FULL', observed
  'Chunks with LocationType ENTITY_TICKING'` (census 689 quoted before it).
- Vision: headless, no screenshot claimed.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.4

Adds the faithful /cu chunks bylocation <loc> status filter over live chunks:
the header is upstream's Chunks with LocationType <loc> and the lines are the
loaded chunks of your level whose full status is exactly that word (FULL,
BLOCK_TICKING, ENTITY_TICKING, INACCESSIBLE; PRIMED and PARTIALLYGENERATED
are accepted but always empty at this pin because no live handle exposes
them). The nearest-first no-argument form from 0.2.3 stays. byTicket and the
plain chunks counts remain unimplemented. All previous commands unchanged
and re-proven in game on the new bytes, built with the released launcher
0.2.110.

## Next slice

`cu chunks byTicket <tic>` gate — the remaining chunks gap: measure
`ChunkRef::tickets` kind strings at 7ec3f5b (`ChunkTicket.kind`, kind+level
sorted, direct tickets only) against upstream ticket names
(`LoadedChunkData.java:94-109`, `ticket.getType().toString()`, plus the
`no_ticket` bucket at `:96`), and the reply distinction (byTicket prints its
header only when a match exists, `:143`). If the kind mapping is honest for
the vanilla ticket types a player chunk actually carries, implement the
filter keeping the substitute and bylocation forms, asserting via
`ctl chat "/cu chunks byticket <word>"` that the exact header
`Chunks with <word> Ticket` and the player's chunk line appear for a word
the player chunk provably carries and that a nonsense word prints nothing,
SELFTEST=1 inverting the word to FAIL EXIT:1 naming the observed reply. If
the mapping is dishonest (e.g. pin kind names are namespaced controller ids
with no upstream equivalent for vanilla types), close as
`blocked(ticket-name-mapping)` with the measured kind list. Fits
server-only/logic; closes the last chunks
sub-form.

## Chunks byTicket (0.2.5, 2026-12-15)

Gate log: `ports/_shared/evidence/crashutilities-chunksbyticket/gate.log`
(copy in `repin-7ec3f5b/gate.log`). Upstream: `byTicket <tic>`
(`LoadedChunksCommand.java:30-32`), tickets classification
`LoadedChunkData.java:94-109` (`no_ticket` bucket `:96`, `TicketType.
toString()` names `:102`), match-only header `Chunks with <word> Ticket`
with silent return on no match (`:141-146`), scope `WorldUtils.java:42-56`.

Measured pin kinds (`ChunkRef::tickets`, direct only; emitters in
`ticket_levels.rs:715-747` + `native_level_refs.rs:480-501`, corroborated by
pin tests `native_level_refs.rs:2456-2518`):

| Pin kind | Upstream word | Verdict |
|---|---|---|
| `player_simulation` | `player` | honest (direct PLAYER ticket at the player's chunk set) |
| `player_loading` | none | unmapped, never matches |
| `portal` | `portal` | honest identity |
| `dragon` | `dragon` | honest identity |
| `forced` | `forced` | honest identity |
| `viewed` | none | unmapped, never matches |
| mod controller id | same string | honest identity |
| (no mapped kinds) | `no_ticket` | honest bucket |
| ender_pearl store (never visited) | `ender_pearl` | not observable: silence |
| start/post_teleport/unknown | — | not observable: silence |

Implemented: `cu chunks byticket <tic:word>` (both roots, level 2) over live
chunks at server tick (same queued `Pending` route as bylocation), pure
`ticket_word`/`chunks_with_ticket`/`ticket_reply` rules (silence = `None`
reply, upstream-exact). Deviations: player-level scope only; pin `(x, z)`
order; no clickable lines; pin-only kinds (`player_loading`, `viewed`)
invisible by design. Census note: at this pin's settings the `player` reply
listed **65** chunks (the pin's simulation set around the player), quoted
in the e2e log rather than asserted exact.

### Ladder (forwarded first; released launcher primary)

unit **44 passed** (41 baseline + 3 ticket), clippy 0 warnings, fmt clean,
build ×2 byte-identical, check 0.2.5 exit 0, fits `7ec3f5b made for`,
verify-sdk-package 1/1 — logs in `repin-7ec3f5b/` (`sdk-*.log`,
`verify-sdk-package-final.log`; red in `evidence/crashutilities-chunksbyticket/sdk-test-red.log`).
Launcher per leg: forwarded EXIT:7 (remote Nightly not 7ec3f5b);
**released 0.2.110 local build, no override** →
`native-7ec3f5b-969f1dd6479b` carrying 0.2.5.

Package: **0.2.5, 40,451 B, sha256
`0b4d2ee2459f2df9220a2dc3feafd5aad918e70fa43c6e605133988ab40d4a6d`**
(after: 0.2.4 was 38,984 B `92084f48...1030`). `runtime.rs` sha256
`fd8b0cd762ef0858e927de945b1d0a58ac06876dd5d032a8621a92de141fa218`.
Registry: 0.2.5 verified unused on main (gate log addendum).

### In-game proof on the new bytes

- **Default** PASS + EXIT:0 — substitute exact (End 841 first `0, 0`, far
  absent; hop `100, 100`; back-End isolation); faithful exact (ENTITY_TICKING
  census 690 incl. `0, 0`; FULL census 112 excl. `0, 0`); byticket:
  `Chunks with player Ticket` exact, census 65, `0, 0` present;
  `cu chunks byticket qqnonsense` silent (no such header in capture);
  entitydata/find/remove, callitemclear, tp refusal/Nether, unstuck exact;
  CONTROL_GAME silent for substitute, faithful and byticket forms.
- **COUNTERFACTUAL=1** PASS + EXIT:0. **SELFTEST=1** FAIL + EXIT:1 —
  `byticket SELFTEST: expected silence, observed header 'Chunks with player
  Ticket'` (census 65 quoted before it).
- Vision: headless, no screenshot claimed.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.5

Adds /cu chunks byticket <tic>: lists the chunks of your level carrying that
ticket type, with upstream's exact header (Chunks with <tic> Ticket) and
silence when nothing carries it. The mapping covers player (the simulation
ticket at your chunk set), portal, dragon, forced and mod ticket kinds, plus
the no_ticket bucket for chunks with no ticket; the pin-only loading/viewed
kinds have no upstream word and never match. The 0.2.3 nearest-first form
and the 0.2.4 status-word form stay. All previous commands unchanged and
re-proven in game on the new bytes, built with the released launcher 0.2.110.

## Next slice

Plain `cu chunks` counts — the last chunks sub-form (upstream
`LoadedChunkData.java:115-123`: `<locationType>: <count>` lines plus
per-ticket counts per location, over the named dimension or all levels).
Gate first on composing the proven live reads (loaded_chunks + full_status
words + mapped ticket words per chunk, all at server tick) into one census
reply, and on whether counts alone (without the GUI note line, which has no
pin equivalent) are worth shipping as the minimal faithful subset; prove in
game via `ctl chat "/cu chunks"` that the parsed `ENTITY_TICKING: <n>` count
equals the bylocation ENTITY_TICKING census from the same run (689/690
shaped) and the `FULL: <n>` count equals its census (112), SELFTEST=1
inverting one expected count to FAIL EXIT:1 naming the observed line. If
census composition cannot be made exact (e.g. chunks the two reads
disagree on), close with the measured disagreement instead of shipping
counts that contradict the filters. Fits server-only/logic; closes the
chunks family.

## Plain chunks counts — blocked(census-propagation-drift) (2026-12-15, audit close)

Gate log: `ports/_shared/evidence/crashutilities-chunkcounts/gate.log`.
Upstream plain form (`LoadedChunksCommand.java:22-33`, census +
note line `LoadedChunkData.java:115-123`) is cited there; the note line has
no pin equivalent (SDK grep for its text: 0 hits) but would have been
printed verbatim.

Verdict: **not landed — `blocked(census-propagation-drift)`**, 0.2.4/0.2.5
behaviour unchanged. A single-snapshot census implementation was built,
TDD-green in unit tests (46 passed at its peak, pure composition exact:
group counts sum to snapshot length), and measured in game twice on
identical bytes with the same disagreement both times:

- bylocation censuses (same run, stationary player in The End):
  ENTITY_TICKING 690, FULL 112; byticket player census 65.
- plain counts snapshot moments later: ENTITY_TICKING **625**,
  BLOCK_TICKING 104, FULL 112 (exact), ticket census `player: 1` only.

Delta is exactly 65 — the player_simulation set. Between the bylocation
and counts commands (seconds apart, player stationary, chunk set stable at
841), the pin's ticket propagation state rebuilt: those 65 chunks' loading
level dropped ENTITY_TICKING → BLOCK_TICKING and their direct ticket became
pin-only `player_loading` (unmapped), leaving one `player` ticket at the
player's own chunk. Cross-command census equality — the only honest proof
for counts — is therefore not achievable at this pin; a counts reply would
contradict the bylocation/byticket replies from the same minute.
Within-snapshot composition itself was exact (groups sum to 841, FULL
matched), so the block is specifically the propagation snapshot symbol:
`loaded_chunks`/`full_status`/`tickets` reads have no cross-command
consistency guarantee (sources rebuild timing in `ticket_levels.rs`).

All counts changes were reverted; the tree rebuilt **byte-identical** to
published 0.2.5 (40,451 B, sha256
`0b4d2ee2459f2df9220a2dc3feafd5aad918e70fa43c6e605133988ab40d4a6d`,
`cmp` against the preserved 0.2.5 build clean; check/fits exit 0 on the
restored package). Attempt evidence:
`repin-7ec3f5b/e2e-default-attempt{1-countsblock,2-censusdrift}.log`
(harness block-parse attempt 1, census-drift attempts on identical bytes);
canonical PASS/FAIL/COUNTERFACTUAL logs are the restored 0.2.5 legs.
Re-check at every repin: if a pin guarantees a consistent ticket snapshot
(or the propagation rebuild cadence becomes observable), the census
composition in the reverted patch (gate log + git-less diff described
there) can land behind the same-run equality assert.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin before any
other chunks work: capture bylocation ENTITY_TICKING/FULL censuses and a
plain-counts probe in one run and compare (the reverted implementation is
described in the gate log; do not redo it if the numbers still drift).
Otherwise the next chunks-adjacent gap is `cu chunks <dim>` scope (upstream
dim argument / all-levels default, `WorldUtils.java:42-56`) for the three
landed forms — gate on a LevelRef-by-dimension read (`host.level(dim)` +
parked levels) and prove per-dimension isolation with distinct chunk
coords per dimension, SELFTEST inverting the dimension expectation.

## Chunks dimension scope (0.2.6, 2026-12-15)

Gate log: `ports/_shared/evidence/crashutilities-chunkdimscope/gate.log`.
Upstream scope (`WorldUtils.java:42-56`: named dim else all levels, unknown
dim caught and silently all-levels) and registration tree
(`LoadedChunksCommand.java:22-33`) are cited there. Plain counts stay
`blocked(census-propagation-drift)` (re-affirmed, not redone).

Per-form verdicts (pin 7ec3f5b, measured in pin source):
- Substitute scoped (`cu chunks <dim> bylocation`): tracked `ChunkTable`
  is keyed by dimension from `chunk_load` events; parked entries persist
  until close (`level_unload` fires only on close, after chunk unloads),
  so the scoped read is exact inside the parked window.
- Faithful bylocation scoped: `host.level(dim)` finds current+parked dims
  (`native_entity_refs.rs:210`); `loaded_chunks` reads parked worlds
  (`native_level_world_result`, `native_level_refs.rs:352`); `full_status`
  is parked-aware (`resident_chunk_ticket_sources`).
- Byticket scoped: same enumeration; `tickets()` is parked-aware likewise.

Grammar: `cu chunks <dimension:word> bylocation [loc]` /
`... byticket <tic>` (upstream tree shape: dim argument before the literal).
The dispatcher's `CommandInvocation` separates literals from named
arguments, so `command_line()` re-inserts a `dimension` argument after the
`chunks` literal (measured in game first attempt: scoped forms fell through
to Usage; unit test `command_line_reinserts_the_dimension_argument_after_chunks`
pins both scoped and tp rendering). Unknown dimension refuses with the
tp line `Unknown dimension <word>` (port deviation: upstream silently
falls back to all levels). No-dim forms unchanged.

### Ladder (forwarded first; released launcher primary per leg)

unit **47 passed** (44 baseline + 2 dim-parse + 1 command_line), clippy
0 warnings, fmt clean, build ×2 byte-identical, check 0.2.6 exit 0, fits
`7ec3f5b made for`, verify 1/1 — logs in `repin-7ec3f5b/` (red + attempt
logs in `evidence/crashutilities-chunkdimscope/`).
Launcher per leg: forwarded EXIT:7 every attempt (remote Nightly absent);
local released 0.2.110 attempts 1-2 hit shared-instance contention
(exit 10, other mods' builds on the shared `e2e` instance — logs kept),
attempt 3 with `--pin-isolated` succeeded: `native-7ec3f5b-d1d16970b17e`
(released, no override) for the default/counterfactual legs. Per the
orchestrator placement correction mid-slice, the SELFTEST leg was
re-issued **forwarded** (`build-slot.sh e2e`, BUILD_LOCAL unset,
far-side ensure-export) and failed as designed far-side.

Package: **0.2.6, 41,779 B, sha256
`6a4535e450f436d85186f9ab19e2f0da61916421b33b46c47726665b798a8677`**
(after: 0.2.5 was 40,451 B `0b4d2ee2...a6d`). Registry: 0.2.6 verified
unused on main (gate log addendum).

### In-game proof on the new bytes

- **Default** PASS + EXIT:0 — pre-existing legs exact (substitute 841/first
  `0, 0`; byticket player 65 + qqnonsense silence; faithful ENTITY 690 /
  FULL 112 exclusion; callitemclear, tp refusal/Nether, unstuck), plus:
  inverse scope from the Nether (`cu chunks the_end bylocation
  ENTITY_TICKING`: header exact, `0, 0` present, nether-only `100, 100`
  absent); from the End against parked Nether — substitute header
  `Chunks in minecraft:the_nether: 841 loaded, showing nearest 64`,
  faithful scoped ENTITY_TICKING census 881 incl. `100, 100`, byticket
  scoped `Chunks with player Ticket` census 2244 (parked sources frozen;
  quoted, not asserted exact); `cu chunks nowhere bylocation` →
  `Unknown dimension nowhere` exact, still in `minecraft:the_end`;
  CONTROL_GAME silent for scoped forms too. Attempt 1 (command_line
  rendering defect) kept as `e2e-default-attempt1-commandline.log`.
- **COUNTERFACTUAL=1** PASS + EXIT:0. **SELFTEST=1** (forwarded far-side
  after orchestrator correction) FAIL + EXIT:1 —
  `substitute scoped header: expected dimension minecraft:the_end,
  observed 'Chunks in minecraft:the_nether: 841 loaded, showing nearest 64'`.
- Vision: headless, no screenshot claimed.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.6

Adds dimension scope to the chunks forms: /cu chunks <dimension>
bylocation, /cu chunks <dimension> bylocation <loc> and /cu chunks
<dimension> byticket <tic> read the named dimension (bare dimension words
and minecraft: spellings accepted; unknown dimensions refuse with
Unknown dimension <word>). Scoped reads work against parked dimensions,
so the Nether can be inspected from the End and vice versa. The
unscoped forms and all other commands are unchanged and re-proven in game
on the new bytes, built with the released launcher 0.2.110.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin (one run:
bylocation censuses vs a counts probe; composition described in the
chunkcounts gate log — do not redo it if numbers still drift). Otherwise
the remaining chunks gap is upstream's all-levels default (no-dim forms
currently read the caller's level only): gate a merged multi-level census
on whether per-level reads with distinct headers can be composed without
conflating same-coordinate chunks across levels, proving isolation per
level in game; if merging cannot be made exact, record it as a stated
deviation and close the chunks family. After chunks, the port's remaining
gaps are `blockentity *` (re-gate `LevelRef::block_entities` at the then
pin) and `i *`/`memoryCheck` (no APIs at 7ec3f5b).

## Chunks all-levels scope (0.2.7, 2026-12-15)

Gate log: `ports/_shared/evidence/crashutilities-alllevels/gate.log`.
Upstream all-levels default (`WorldUtils.java:42-56`: no dim argument →
ALL levels; merged maps in `LoadedChunkData` conflate same coordinates
across levels by design) is cited there against the landed scoped
composition. Verdict: **expressible without conflation** as additive
sectioned forms — the unscoped (caller-level) and scoped forms are
unchanged; new `cu chunks all bylocation [loc]` / `cu chunks all byticket
<tic>` reply with one `[<dimension>]`-sectioned block per level
(overworld, the_nether, the_end), each section exactly that level's scoped
reply (substitute header+nearest, faithful header-only when closed,
byticket silence as a bare marker). Deviation recorded: upstream merges
into one unattributed set; sectioning is this port's no-conflation
composition. Pure rule: `runtime::level_sections` (same coordinate in two
levels retained in both sections — unit-pinned).

Census-drift re-check row: `blocked(census-propagation-drift)` stands at
this pin (ENTITY 690→625 Δ65 measured in the counts slice, FULL exact).
Re-check due at the NEXT pin with one bylocation-vs-counts probe run;
do not redo the counts composition if drift persists. This slice did not
run that probe (gate proved it is not the composition blocker here:
per-level reads are the proven scoped reads).

### Ladder (forwarded first via build-slot e2e/run; released launcher primary)

unit **49 passed** (47 baseline + 2 all-levels parse/section), clippy
0 warnings, fmt clean, build ×2 byte-identical, check 0.2.7 exit 0, fits
`7ec3f5b made for`, verify 1/1 — logs in `repin-7ec3f5b/` (red in
`evidence/crashutilities-alllevels/sdk-test-red.log`).
Launcher per leg: forwarded e2e legs built the game far-side via
ensure-export (released 0.2.110; slot logs show the far-side ctl shim);
no pin-built override was used this slice.

Package: **0.2.7, 43,367 B, sha256
`d2efb1dc2d10ece290cd2c442a91c93719a54b963f6b36b309f75b3a1c93378b`**
(after: 0.2.6 was 41,779 B `6a4535e4...8677`). `runtime.rs` sha256
`3d6b19869412a20ebf003e98fc8d245dd7e15bbc85b5e9d36a0afb04ba76ca75`.
Registry: 0.2.7 verified unused on main (gate log addendum).

### In-game proof on the new bytes (forwarded legs)

- **Default** PASS + EXIT:0 — all prior legs exact (substitute 841;
  byticket player 65 + qqnonsense silence; faithful 690/112; scoped legs
  881/2244 parked readings), plus all-levels: markers
  `[minecraft:overworld] [minecraft:the_nether] [minecraft:the_end]` in
  order; faithful section headers ×3 with the shared coordinate `0, 0`
  in exactly 2 sections (nether+end — honest same-coordinate staging,
  no conflation); byticket sections ≥1 header with `0, 0` listed;
  CONTROL_GAME silent for all-levels forms. Attempts 1 (entitydata
  far-side timing flake) and 2 (harness block extraction) kept named.
- **COUNTERFACTUAL=1** PASS + EXIT:0 (forwarded). **SELFTEST=1**
  (forwarded) FAIL + EXIT:1 — `all-levels second section: expected
  [minecraft:the_end], observed '[minecraft:the_nether]' (markers:
  [minecraft:overworld] [minecraft:the_nether] [minecraft:the_end])`.
- Vision: headless, no screenshot claimed.

Artefact cleanup (owner ruling 2026-12-15): after legs recorded, deleted
this slice's local export cache and native build dirs and the forwarded
remote export/native build used by the forwarded legs (paths+sizes in
the slice report); slot caches, Nightly/SDK channels, delivered .hmod
and evidence untouched.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.7

Adds all-levels forms /cu chunks all bylocation [<loc>] and /cu chunks all
byticket <tic>: the reply is sectioned per level (overworld, nether, end),
each section exactly that level's scoped reply, so a chunk coordinate
present in two levels is attributed to both instead of merging into one
unattributed list as upstream does. Closed dimensions contribute their
header-only (or silent, for byticket) section honestly. The caller-level
and dimension-scoped forms are unchanged. All previous commands unchanged
and re-proven in game on the new bytes, built with the released launcher
0.2.110.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; composition described in the chunkcounts
gate log — do not redo it if drift persists). Otherwise re-gate
`blockentity *` at the then-current pin: `LevelRef::block_entities` exists
at 7ec3f5b (measured during the dim-scope gate screening: box-range
enumeration + `remove_block_entity`), so the slice is: gate the
`BlockEntityAt` payload (type id/pos fields in generated api), then
implement `cu blockentity find` (box around caller, parsed type+pos lines)
and deletion only if the removal surface proves exact, with SELFTEST
inverting the found count. Fits server-only/logic; closes the last
`s` gap family after chunks.
