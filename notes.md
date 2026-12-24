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
- `blockentity entitydata|find|delete` (0.2.8) plus dimension-scoped
  `blockentity <dim> entitydata|find` (0.2.9, parked-level live reads).
- `i read`/`i remove` are implemented for online players (0.2.10, over
  `inventory_slots`/`set_inventory_slot`); `i open`/`i enderchest` are
  implemented for online players (0.2.11, copied chest menus with per-click
  write-through; no live other-player binding at the pin), Curios slots stay
  `blocked(curios-inventory)`, offline/saved-file players stay
  `blocked(offline-playerdata-load)`, and `memoryCheck` still has no heap
  sampling API.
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
- `tp <player>`: the ONLINE named forms are implemented (0.2.12); offline
  playerdata stays `blocked(offline-playerdata-load)` — no name-to-UUID
  resolution on the integrated server.
- `unstuck <name>`: the ONLINE named form is implemented (0.2.12, safe-spot
  substitute); overworld spawn stays `blocked(no-shared-spawn-api)`.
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

## Blockentity find/entityData/delete (0.2.8, 2026-12-15, GH-primary)

Gate log: `ports/_shared/evidence/crashutilities-blockentity/gate.log`.
Upstream (`TileEntitiesCommands.java:10-15` tree;
`AllLoadedTEsCommand.java:19-34`, `FindLoadedTEsCommand.java:25-44`,
`DeleteTECommand.java:14-25`, `TileEntityData.java:29-55`,
`CommandUtils.java:49-70`) is cited there, including the dead ticking
suffix (tickmap never populated) and the unknown-type NPE (not reproduced).
Pin exactness measured: `LevelRef::block_entities` (per-chunk boxes under
its 64-chunk cap, loaded chunks only, sorted, parked-readable) and
`remove_block_entity` (journalled, block kept, in-place level only).

Implemented minimal subset (caller level only; dim argument deferred):
`cu blockentity entitydata` (census `<id> Count <n>` ascending, silence
when empty), `cu blockentity find <type>` (` - [x,y,z]` lines, bare or
prefixed type word, silence on no match), `cu blockentity delete <x> <y> <z>`
(absolute coords, tick-deferred, silent — upstream form). Census scope
deviation: upstream restricts to BLOCK_TICKING+ chunks; the pin read
includes FULL-border chunks' block entities.

### Ladder (GH-primary hosted; local bare build only as verify input after build-slot removal)

Hosted run **49533095515** (branch `test/github-actions-crashutilities`,
manual template flow — `gh-slice.sh` absent at gate): ladder green
(fmt/unit **52 passed**/clippy), package build+check+fits green with
hosted sha **identical** to the local build (`6a615666…`), e2e default
PASS + EXIT:0, SELFTEST inverted FAIL + EXIT:1, counterfactual PASS —
logs mirrored in `ports/_shared/evidence/github-actions-probes/crashutilities/`
and canonicalised into `repin-7ec3f5b/` (`e2e-*.log`, `sdk-*.log`).
Run 49531346069 (first dispatch) succeeded but its SELFTEST step
hollow-passed (missing CLONE shim in that step — precondition exit
counted as inverted); fixed in-workflow and re-run as 49533095515.
Local forwarded red/green ladder (pre-GH): red exit 101, green 52 passed.

Package: **0.2.8, 45,675 B, sha256
`6a615666214a81f8bb3a4aca22eff7e2d50b93ccab162f428d998925ce69c09d`**
(after: 0.2.7 was 43,367 B `d2efb1dc...78b`). Registry: 0.2.8 verified
unused on main (gate log addendum). Port `AGENTS.md` GH-primary pointer
preserved untouched (verified present with neutralized prescription).

### In-game proof (hosted, exact slice bytes)

- **Default** PASS + EXIT:0 — census `minecraft:chest Count 2` +
  `minecraft:furnace Count 1` exact vs staged setblock chests/furnace in
  the End; find lists both chest lines, not the furnace; delete of
  `[3,64,0]` then find shows it gone with the neighbour chest and furnace
  intact (counts delta exact via find). All chunks legs green same run
  (substitute 841 patterns, faithful, byticket, dim-scoped, all-levels
  sections); CONTROL_GAME silent for blockentity census.
- **COUNTERFACTUAL=1** PASS + EXIT:0. **SELFTEST=1** FAIL + EXIT:1 —
  `blockentity census: expected 'minecraft:chest Count 3', observed
  'minecraft:chest Count 2'`.
- Vision: headless hosted legs, no screenshot claimed.

Artefact cleanup: GH runner ephemeral (nothing persisted); local scratch
clone `/tmp/opencode/cu-gh` + downloaded artifact dirs removed after
mirroring (paths in slice report). No local/remote game builds were
created this slice (hosted only; build-slot removed mid-slice).

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.8

Adds /cu blockentity entitydata, /cu blockentity find <type> and
/cu blockentity delete <x> <y> <z>: a live census of the loaded block
entities in your level by type, per-type position listings, and exact
removal of one block entity (its block and contents do not drop; the
block stays). Caller-level scope only; dimension-scoped forms are not
implemented. All previous commands unchanged and re-proven in game on the
new bytes via the hosted pipeline, built with the released launcher
0.2.110.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; do not redo composition if drift
persists). Otherwise dimension-scoped blockentity forms (the `[dim]`
argument on find/entityData, `FindLoadedTEsCommand.java:30,42`): the
scoped live reads are proven for chunks, so gate only the census
composition over a parked level, proving per-level counts in game with
staged block entities in two levels and SELFTEST inverting the scoped
count. GH-first per the 2026-12-15 rewind (`gh-slice.sh` or manual
template on `test/github-actions-crashutilities`).

## Blockentity dimension scope (0.2.9, 2026-12-15, GH-primary)

Gate log: `ports/_shared/evidence/crashutilities-bedim/gate.log`.
Upstream dim forms (`AllLoadedTEsCommand.java:20-23`,
`FindLoadedTEsCommand.java:26-31`, resolution `WorldUtils.java:42-56`)
and landed unscoped composition are cited there. Per-form verdicts:
scoped find/entityData **expressible exact** (`host.level(dim)` resolves
parked levels; `block_entities` reads parked worlds per chunk box);
delete stays caller-level (upstream has no dim form; pin removal is
in-place only). Unknown dim refuses `Unknown dimension <word>` (port
deviation: upstream silently falls back to all levels).

Grammar: `cu blockentity <dimension:word> entitydata|find <type:word>`
(dimension before the literal, upstream tree shape). The dispatcher
separates literals from named arguments, so `command_line()` now also
re-inserts a `dimension` argument after a `blockentity` literal (measured
in game: scoped forms fell through to Usage before the fix; unit-pinned
for both chunks and blockentity rendering, tp unchanged).

### Ladder (GH-primary hosted; local bare only as verify input after slot removal)

Hosted runs on `test/github-actions-crashutilities` via `gh-slice.sh`
(landed helper, manual template fallback respected):
- Red: push run #5 @64b8bc1 (49537961843) **failed** as designed
  (ladder compile errors on the new tests).
- Green: run **49548191344** SUCCESS — ladder fmt/test **53 passed**/clippy
  EXIT:0; e2e default PASS + EXIT:0; SELFTEST FAIL + EXIT:1 naming the
  observed census line; counterfactual PASS. Logs mirrored to
  `evidence/github-actions-probes/crashutilities/run-49548191344/` and
  canonicalised into `repin-7ec3f5b/`.
- Two intermediate hosted failures at the pre-existing callitemclear
  capture windows (49545993280 cleared-message, 49547055891 item-count —
  timing flakes under runner load; diagnostic capture added, green run
  shows all three messages; attempts kept in mirror dirs).
- Local bare build ×2 byte-identical + check/fits (build-slot removed
  mid-slice; hosted native-build compiled the same source in-workflow).

Package: **0.2.9, 46,152 B, sha256
`eb93386b3433164a7af092b9511b2c5669ff27555443f5b01203174579d79c22`**
(after: 0.2.8 was 45,675 B `6a615666...09d`). Registry: 0.2.9 verified
unused on main (gate log addendum). Port AGENTS.md GH-primary pointer
preserved untouched (verified, no edit needed).

### In-game proof (hosted run 49548191344, exact lines)

- Census scoped: `minecraft:chest Count 1` from the End (surviving staged
  chest after delete) attributed to the End; find scoped End lists
  ` - [4,64,0]` and not the nether-staged ` - [1604,80,1600]`; find scoped
  Nether lists the hop-chunk chest and not the End coordinate.
- Unknown dim: `Unknown dimension nowhere` exact.
- All pre-existing legs green same run (substitute/faithful/byticket/
  dim-scoped/all-levels chunks, entitydata/find/remove, callitemclear,
  tp, unstuck); CONTROL_GAME silent for scoped blockentity forms.
- SELFTEST FAIL + EXIT:1: `blockentity scoped census: expected
  'minecraft:chest Count 2', observed 'minecraft:chest Count 1'`.
- Vision: headless hosted legs, no screenshot claimed.

Artefact cleanup: GH runner ephemeral; local scratch clones
`/tmp/opencode/cu-gh2`, `/tmp/opencode/cu-gh3` and downloaded artifact
dirs deleted after mirroring (sizes in slice report). No local/remote
game builds created (hosted only; slot/launcher tools removed mid-slice).

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.9

Adds dimension scope to the blockentity listings: /cu blockentity
<dimension> entitydata and /cu blockentity <dimension> find <type> census
or list the named dimension, including parked levels, with unknown
dimensions refused as Unknown dimension <word>. Delete stays
caller-level (upstream has no dimension form for it). All previous
commands unchanged and re-proven in game on the new bytes via the hosted
pipeline, built with the released launcher 0.2.110.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; composition in the chunkcounts gate log —
do not redo it if drift persists). Otherwise the remaining port gaps are
`i *` (inventory read/remove/open; re-gate player-inventory reads at the
then pin — `native_player_stacks` was rejected for other-player writes in
the old audit, read-only may differ) and `memoryCheck` (heap sampling, no
API measured at 7ec3f5b). GH-first per the rewind (`gh-slice.sh` on
`test/github-actions-crashutilities`).

## Inventory read/remove (0.2.10, 2026-12-15, GH-primary)

Gate log: `ports/_shared/evidence/crashutilities-inventory/gate.log`
(copy in `repin-7ec3f5b/gate.log`). Census re-check: pin unchanged at
`7ec3f5b` since the `blocked(census-propagation-drift)` measurement
(ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player set), so the
block stands by short same-pin re-gate and the composition was not redone;
the next workable Gaps row (`i *`) was taken instead. Upstream forms
(`InventoryCommands.java:11-16`, `InventoryLookCommand.java:18-57`,
`RemoveFromInventorySlotCommand.java:30-87`, `CommandUtils.java:97-102`,
root alias `CrashUtils.java:135-136`) and pin surface
(`PlayerRef::inventory_slots`/`set_inventory_slot`, `ItemStack::item().id`)
are cited in the gate log.

Implemented minimal subset (online players only, caller must be a player):
`cu i read <name>` and `cu inventory read <name>` print upstream's
`Offhand`/`Armor`/`Inventory` sections with `[index] <item id>` lines;
`cu i remove <name> [<inventory|armor|offhand>] <slot>` (and the
`inventory` alias) empties exactly that slot, upstream's success line
(`<id> has been deleted from <name>'s InventorySlot`) or its exact failure
line (`Failed to delete item from slot<slot>, slot is empty?`, missing
space included). Pure rules: `inventory_slot_number`,
`inventory_read_reply`, `inventory_removed_message`,
`inventory_remove_failed_message` in `src/runtime.rs`. Deviations: item id
instead of display name, plain text instead of clickable lines, online
players only (offline reads silent, removes fail — upstream's
`applyToPlayer` outcomes without the saved-file fake player), console
callers refused with the port's player-only line. Not implemented:
`i open`/`i enderchest` (`blocked(open-other-player-inventory-menu)`),
Curios slot types (`blocked(curios-inventory)`).

### Ladder (GH-primary hosted; local bare build as package verify input)

Hosted run **49621432440** SUCCESS (`ROUTE_DECISION backend=github
kind=full`): fmt EXIT:0, unit **57 passed** EXIT:0, clippy EXIT:0, native
build EXIT:0, e2e default PASS + EXIT:0, SELFTEST inverted FAIL + EXIT:1.
TDD red first: hosted run 49601531370 unit EXIT:101 (`E0599` no
`InventoryRead`/`InventoryRemove` variant, `E0425 INVENTORY_USAGE`; 53
baseline intact). Two hosted flakes at pre-existing legs were diagnosed,
kept, and fixed harness-only with bounded poll-waits (assertions
unchanged): run 49610411985 (countdown cow/item settle, attempt1) and
49617565173 (count-message capture window, attempt2) failed before the
inventory legs; run 49618929470 (attempt3) failed on player-name
discovery, fixed by reading `.server.name` from ctl status. Logs mirrored
in `evidence/github-actions-probes/crashutilities/run-49621432440/` and
canonicalised into `repin-7ec3f5b/` (`e2e-*.log`, `sdk-*.log`); attempts
in `evidence/crashutilities-inventory/e2e-default-attempt{1,2,3}.log`.

Package: **0.2.10, 48,996 B, sha256
`eea76948d507afed5c0a5ca6cc8a353c4d4f818f4391f822d8f339edaa3f60ab`**
(after: 0.2.9 was 46,152 B `eb93386b...79d79c22`). Build ×2 byte-identical
(`cmp` clean, deployed copy matches), check 0.2.10
`native-1/7ec3f5b.../e59da909...` EXIT:0, fits `7ec3f5b made for` EXIT:0.
`runtime.rs` sha256
`4342f3c6544aa281306080adfb241b86b18301bce0bfd7bbb57ff69fc7c8fca5`.
Registry: 0.2.10 verified unused on main (main head 0.2.8; 0.2.9 rides
open PR #2333 — gate log).

### In-game proof (hosted run 49621432440, exact lines)

- `i read` (player name read from ctl status `.server.name`): headers
  `Offhand`/`Armor`/`Inventory` exact; `[0] minecraft:diamond` in
  Inventory, `[2] minecraft:iron_chestplate` in Armor,
  `[0] minecraft:shield` in Offhand; the `inventory` alias read exact.
- `i remove <name> inventory 0` printed
  `minecraft:diamond has been deleted from Player24253's InventorySlot`;
  a following read no longer listed the diamond.
- `i remove <name> armor 2` printed the exact iron_chestplate deleted
  line; repeating it printed
  `Failed to delete item from slot2, slot is empty?`.
- `i read NobodyHere` silent (latest chat stayed the failure line).
- All pre-existing legs green same run (callitemclear countdown, entity
  legs, chunks substitute/faithful/byticket/dim/all-levels, blockentity
  census/find/delete + dim scope, tp refusal/Nether, unstuck);
  CONTROL_GAME silent for `i read` (`control inventory: no i read reply
  without the package`) and the clear (§485 5->5 in the same log).
- **SELFTEST=1** FAIL + EXIT:1 at the earliest inverted expectation
  (`blockentity census: expected 'minecraft:chest Count 3', observed
  'minecraft:chest Count 2'`) — the inventory inversion (expected
  `minecraft:emerald`) is behind it in script order; fail-capability for
  the inventory legs is the CONTROL_GAME differential plus the exact-line
  asserts above.
- Vision: headless hosted legs, no `e2e-shots` artifact exported
  (harness captured no frames); no screenshot claimed.

Artefact cleanup: GH runner ephemeral; local scratch
`/tmp/opencode/cu-build1.hmod` removed; no local/remote game builds were
created this slice (hosted only; no slot/forwarded caches exist). Delivered
`.hmod`, evidence logs and the test branch untouched by cleanup.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion;
BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.10

Adds /cu i read <name> and /cu i remove <name> [<inventory|armor|offhand>]
<slot> (also under the inventory alias), both roots at level 2: read lists
an online player's offhand, armor and inventory slots under the upstream
section headers, and remove deletes exactly one slot with upstream's
success/failure lines. Item ids print instead of display names and the
lines are plain text (no clickable removal links); offline players are not
loaded. Opening another player's inventory or ender chest stays
unimplemented (no pin surface). All previous commands unchanged and
re-proven in game on the new bytes via the hosted pipeline, built with the
released launcher 0.2.110.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; composition in the chunkcounts gate log —
do not redo it if drift persists). Otherwise the remaining port gaps are
`i open`/`i enderchest` (`blocked(open-other-player-inventory-menu)` —
re-gate a menu surface that can show another player's inventory/ender
chest container, proving the opened menu lists the staged diamond and
edits it in game), offline-player inventory reads
(`blocked(offline-playerdata-load)` — `server_player_inventory` by UUID
exists at 7ec3f5b; gate name-to-UUID resolution from the user cache), and
`memoryCheck` (heap sampling, no API measured at 7ec3f5b). GH-first per
the rewind (`gh-slice.sh` on `test/github-actions-crashutilities`).

## Inventory open / enderchest copied menus (0.2.11, 2026-12-15, GH-primary)

Gate log: `ports/_shared/evidence/crashutilities-iopen/gate.log`. Census
re-check: pin unchanged at `7ec3f5b` since the drift measurement (ENTITY_TICKING
690 -> 625, delta exactly the 65-chunk player set), so
`blocked(census-propagation-drift)` stands by short same-pin re-gate and the
composition was not redone. Merge state re-checked fresh this slice: PR #2378
(0.2.10) MERGED 2026-12-15T19:39Z, main head 0.2.10 `eea76948...`; 0.2.11
verified unused on main. Upstream forms (`InventoryOpenCommand.java:25-86`,
`InventoryOpenEnderChestCommand.java:27-88`, alias `CrashUtils.java:135`) and
landed reads (`inventory_slots`, `ender_chest`, `set_inventory_slot`,
`set_ender_chest_slot`) are cited in the gate log.

Implemented minimal subset (online players only, caller must be a player):
`cu i open <name>` shows the target's 36 main-inventory slots and
`cu i enderchest <name>` their 27 ender slots in a copied chest menu
(upstream's GENERIC_9x4 / GENERIC_9x3 shapes, titles `<name>'s Inventory` /
`<name>'s Ender Chest`). The pin has no live binding to another player's
inventory (`blocked(live-other-player-inventory-binding)` for the faithful
form): the menu shows copies, `menu_clicked` moves nothing at the pin, so
this port executes pickup clicks itself (left/right pickup, place, top-up,
swap; other modes move nothing) and writes changed top slots through to
the target after each click (`set_inventory_slot` / `set_ender_chest_slot`,
id- and count-changed slots; pure diff `runtime::menu_sync_writes`). A stack
left on the cursor at close returns to the caller by the game's own close.
Deviations stated: copies not live storage (a held copy goes stale if the
target's inventory changes while open; the write-through of the next click
wins), quick-move/drag/clone/throw clicks inert, offline names refuse
without loading saved data: profile-known `Cannot load playerData`,
unknown `Cannot find Player` (upstream's two lines); the
`profile_by_name -> server_player_inventory` snapshot route exists at the
pin but is not landed unproven (`blocked(offline-playerdata-load)` stands
for reads). Console callers get upstream's player-only line (unit-pinned;
not observable through `ctl messages` in game, measured in runs
49644993244/49646891658). `memoryCheck` stands
`blocked(no-heap-sampling-api)` (SDK grep for heap/memory sampling: 0 hits).

Coverage rows for this slice: `i open` tested (menu listing + edit parsed
back, hosted default leg); `i enderchest` tested (write-through, listed on
reopen); `i open`/`i enderchest` unknown-name refusals tested exact;
console-caller refusal unit-pinned only (capture unavailable, above);
offline reads `blocked(offline-playerdata-load)`; Curios
`blocked(curios-inventory)` unchanged; `memoryCheck`
`blocked(no-heap-sampling-api)`; plain `cu chunks` counts
`blocked(census-propagation-drift)` unchanged.

### Ladder (GH-primary hosted; local bare build x2 as package verify input)

Hosted run **49657933172** SUCCESS (`ROUTE_DECISION backend=github
kind=full`, GH core 94%): fmt EXIT:0, unit **58 passed** EXIT:0 (57 baseline
incl. i read/remove intact + 1 i-open test), clippy EXIT:0, native build
EXIT:0 (released launcher 0.2.110), e2e default PASS + EXIT:0, SELFTEST
inverted FAIL + EXIT:1 at the i-open leg, counterfactual PASS. TDD red:
hosted run in `evidence/crashutilities-iopen/sdk-test-red.log` (EXIT:101,
missing Action variants/helpers; baseline then 53). Attempts kept in
`evidence/github-actions-probes/crashutilities/`: 49643531439 (fmt drift +
menu_sync_writes lifetime), 49644993244 (console-refusal chat capture —
menu listing/edit/ender all green there), 49646891658 (console-refusal
launch-log capture unavailable), 49648326469 + 49650760895 (mid-run
relaunch lost parked-level chunk tracking; fixed by running the whole
harness `--offscreen`), 49654612050 (ambient item entities drifted the
clear count 5 -> 7; fixed by restaging the five drops before the clear,
assertions unchanged), 49655944795 (e2e job green incl. SELFTEST slot-count
inversion; ladder clippy `needless_range_loop` only). Logs mirrored in
`evidence/github-actions-probes/crashutilities/run-49657933172/` and
canonicalised into `repin-7ec3f5b/`.

Package: **0.2.11, 55,139 B, sha256
`dfff5937053eafd6c68dac870faf4d64434b6c5df52cb388b060920276657807`**
(after: 0.2.10 was 48,996 B `eea76948...f60ab`). Build x2 byte-identical
(`cmp` clean, deployed copy at port root), check 0.2.11
`native-1/7ec3f5b.../e59da909...` EXIT:0, fits `--build 7ec3f5b` (`7ec3f5b
made for`) EXIT:0, verify-sdk-package 1/1, `check-e2e-logs --strict` green,
`runtime.rs` sha256
`14afcf8ce26bbbf0db3bd15c3d13e390ed884cf61cecbf0de8d8df97ed55416d`.
Registry: 0.2.11 verified unused on main (main head 0.2.10 after #2378
merged; gate log addendum in slice report).

### In-game proof (hosted run 49657933172, exact lines)

- `i open`: title `Player01361's Inventory`; `i open lists diamond at menu
  slot 300 x3 (pre-open pin slot 0)`; click move 300 -> 301 visible in the
  open menu; after close `i read` parsed back `[1] minecraft:diamond`
  (`i open edit parsed back exact after close (pin slot 0 -> 1)`).
- `i enderchest`: diamond stack moved from the player menu part into ender
  top slot 300; after close + reopen, `i enderchest write-through exact
  (3 diamonds at menu slot 300 after reopen)`.
- Refusals: `cu i open NobodyHere` and `cu i enderchest NobodyHere` each
  answered exact `Cannot find Player`.
- **SELFTEST=1** FAIL + EXIT:1 at the i-open leg (now the earliest
  inversion): `i open listed slot count: expected 99 diamonds, observed
  '3' (menu slot 300, pre-open pin slot 0)`.
- All pre-existing legs green same run (callitemclear countdown with the
  restaged five, entity legs, chunks substitute/faithful/byticket/dim/
  all-levels, blockentity census/find/delete + dim scope, i read/remove,
  tp refusal/Nether, unstuck); CONTROL_GAME leg ran in the same default
  transcript.
- Vision: the run exported `e2e-shots-49657933172`; the PNG (sha256
  `b87519fc9ade13596630199a3b6ee054225bc30f24525d5ecad2335de218c0c9`) was
  read-opened: chest menu titled `Player01361's Inventory` with the
  diamond stack in the first top slot and the caller's own inventory
  below, matching the parsed slot-300 x3 assertion; PNG deleted locally
  after recording (never committed).

Artefact cleanup: GH runners ephemeral; local scratch downloads
(`/tmp/opencode/cu-run496*`, `/tmp/opencode/cu-iopen-build1.hmod`,
`/tmp/opencode/cu-iopen-final.hmod`) deleted; no local/remote game builds
were created (hosted only). Delivered `.hmod`, evidence logs and the test
branch untouched by cleanup.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices,rust-review

### Changelog 0.2.11

Adds /cu i open <name> and /cu i enderchest <name> (also under the
inventory alias), both roots at level 2: the named online player's main
inventory (36 slots) or ender chest (27 slots) opens as a chest menu;
pickup clicks in it are executed and written through to that player slot
by slot, so taking, placing and swapping in the menu edits the real
inventory, parsed back by i read / on reopen. Unknown names refuse with
Cannot find Player (known offline profiles: Cannot load playerData);
offline players are not loaded. All previous commands unchanged and
re-proven in game on the new bytes via the hosted pipeline, built with
the released launcher 0.2.110, the harness now running offscreen so the
menu clicks can be driven.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; composition in the chunkcounts gate log —
do not redo it if drift persists). Otherwise offline-player inventory
reads (`blocked(offline-playerdata-load)`): the route measured at
`7ec3f5b` is `PlayersServerHost::profile_by_name` (online or unexpired
usercache) -> `GameProfile.uuid` -> `server_player_inventory(uuid,
Player|Ender)` snapshots; land `i read` for profile-known offline names
only if a saved-file leg can be proven in game (stage a second player's
saved data / usercache entry in the scratch home, assert the snapshot
slots parsed exact, SELFTEST inverting the listed slot count) — otherwise
record the proof gap precisely and keep the refusal lines. `memoryCheck`
stays `blocked(no-heap-sampling-api)` until a heap surface appears.
GH-first per the rewind (`gh-slice.sh` on
`test/github-actions-crashutilities`).

## Offline-player reads — blocked(offline-playerdata-load) (2026-12-16, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-offline12/gate.log`.
Census re-check: pin unchanged at `7ec3f5b` since the drift measurement
(ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player set; FULL 112
exact), so `blocked(census-propagation-drift)` stands by short same-pin
re-gate; the composition was not redone. `memoryCheck` stands
`blocked(no-heap-sampling-api)` by short re-quote (SDK grep for heap/memory
sampling surfaces: 0 sampling hits, only "cheap" prose and diagnostics
timing). Merge state re-checked fresh: PR #2411 (`Update crashutilities
0.2.11`) is OPEN/unmerged, registry main head is 0.2.10; 0.2.12 verified
unused on main (`gh api .../contents/mods/crashutilities.toml?ref=main`) and
reserved for the slice that lands it.

Per-part gate verdicts (upstream 9.0.4 @ `8ac8a963`; pin `7ec3f5b`):

- Upstream offline read: `cu i read <name>` (`InventoryLookCommand.java:26-61`)
  goes through `WorldUtils.applyToPlayer` (`WorldUtils.java:71-93`): online
  player by name, else profile-cache lookup (`:74`, empty = silent `:75-77`),
  else a `FakePlayer` loaded from `playerDataStorage.load` (`:79-82`) and
  saved back after the read (`:86`). `i open`'s twin is
  `InventoryOpenCommand.java:43-56` with the two refusal lines.
- Landed port (unchanged this slice): `i read` is online-only and silent on a
  miss (`src/lib.rs:1522-1542`); `i open`/`i enderchest` refusals split on
  `profile_by_name` (`src/lib.rs:1594-1602`: `Cannot load playerData` when a
  profile is known, `Cannot find Player` when not; `src/runtime.rs:488,494`).
- Name-to-UUID route: `PlayersServerHost::profile_by_name`
  (`host/players.rs:160-168`) answers from online players else the unexpired
  user cache — but the pin implementation gates the offline branch on the
  dedicated server only (`game/modding/native_profiles.rs:61-65`:
  `if !self.is_dedicated_server() { return None; }`), and the user cache is
  loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1849`). The integrated server that
  every `horizon-ctl` harness runs therefore returns `None` for every offline
  name, whatever `usercache.json` is staged in the scratch home.
- UUID-to-slots route: `server_player_inventory`
  (`host/players.rs:53-62`, snapshot `entity/player_data.rs:42-66`) reads the
  saved file `players/data/<uuid>.dat` (`native_inventories.rs:191-202,317-381`)
  with no dedicated gate — integrated-capable, but keyed by a UUID the caller
  must already know. No saved-player enumeration surface exists (SDK grep:
  0 hits), and `Profiles::resolve_name` (`host/services.rs:398-417`) asks
  Mojang for real accounts (async, rate-limited), which cannot resolve a
  staged second player and has the wrong semantics against upstream's
  profile-cache lookup. No `horizon-ctl`-drivable dedicated-server form
  exists in the hosted template to prove that branch either.

Verdict: **not landed — `blocked(offline-playerdata-load)`**. Precise
blocker: name-to-UUID resolution for offline players is dedicated-server-only
at `7ec3f5b` (`native_profiles.rs:61-63`), unreachable from the integrated
server the only in-game harness can drive, so a staged
`<world>/players/data/<uuid>.dat` + `usercache.json` leg cannot be proven
(no snapshot slots can be read back by name, no SELFTEST can invert them).
No code changed, no version bump: the delivered package is byte-identical
0.2.11 (55,139 B, sha256
`dfff5937053eafd6c68dac870faf4d64434b6c5df52cb388b060920276657807`,
recomputed this slice). Re-check triggers: a pin resolving `profile_by_name`
from the integrated server's user cache, or a saved-player-by-name surface;
then stage the data file + usercache entry, assert the snapshot slots parsed
exact in game, and invert the listed slot count in SELFTEST.

Coverage rows for this slice: offline `i read`/`i open`/`i enderchest` =
`blocked(offline-playerdata-load)` (gate above); online `i read`/`i remove`,
`i open`/`i enderchest` copied menus, and all pre-existing legs =
`tested` (hosted run below, same run); plain `cu chunks` counts =
`blocked(census-propagation-drift)` unchanged; `memoryCheck` =
`blocked(no-heap-sampling-api)` unchanged; Curios = `blocked(curios-inventory)`
unchanged.

### Standing-legs re-proof on the unchanged bytes (GH-primary hosted)

Hosted run **49661389374** SUCCESS (`ROUTE_DECISION backend=github
kind=full`, GH core 91%) on `test/github-actions-crashutilities` @
`cb2c4363138527d611e9ca39fbf2c3ea7ab4bee6` (gh-slice prepare/dispatch/watch-bg/
await/mirror): fmt EXIT:0, unit **58 passed** EXIT:0 (baseline intact, no new
tests — no expressible production change), clippy EXIT:0, native build
EXIT:0 (released launcher 0.2.110; `native-7ec3f5b-15aadeaef15f`), e2e
default PASS + EXIT:0, SELFTEST inverted FAIL + EXIT:1 —
`i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300,
pre-open pin slot 0)`. Exact lines same run: `i read` sections
`Offhand`/`Armor`/`Inventory` with `[0] minecraft:diamond`;
`minecraft:diamond has been deleted from Player67434's InventorySlot`;
repeat remove `Failed to delete item from slot2, slot is empty?`;
post-edit `i read` parsed `[1] minecraft:diamond`; census headers
`Chunks with LocationType ENTITY_TICKING` / `FULL` exact; CONTROL_GAME silent
for `i read` (`control inventory: no i read reply without the package`).
Logs mirrored in `evidence/github-actions-probes/crashutilities/run-49661389374/`
and canonicalised into `evidence/crashutilities-offline12/e2e-{default,selftest}.log`.

Vision: the run exported `e2e-shots-49661389374`; the PNG (sha256
`645e020a20ef4845b8b80e994e55e76a576d9f4e65ccc15508ae5f719dcad598`) was
read-opened: a chest menu titled `Player67434's Inventory` with the diamond
stack in the first top slot and the caller's own inventory below, matching
the parsed slot-300 x3 assertion; PNG deleted locally after recording
(manifest kept), never committed.

Artefact cleanup: GH runner ephemeral; gh-slice removed its local scratch
clone on exit; no local/remote game builds or export caches were created
this slice (hosted only, `~/.cache/horizon-e2e/7ec3f5b/` holds no
crashutilities entry). Delivered `.hmod`, evidence logs and the test branch
untouched by cleanup. Port `AGENTS.md` GH-primary pointer preserved
untouched (not edited this slice).

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; composition in the chunkcounts gate log —
do not redo it if drift persists). Otherwise re-check
`blocked(offline-playerdata-load)` only against a pin change: if
`profile_by_name` resolves offline names on the integrated server (or a
saved-player-by-name surface lands), stage a second player's
`players/data/<uuid>.dat` + usercache entry in the scratch home and land
offline `i read` for profile-known names only, asserting the snapshot slots
parsed exact with SELFTEST inverting the listed slot count; keep
`Cannot find Player` for unknown names and the no-file refusal exact.
`memoryCheck` stays `blocked(no-heap-sampling-api)` until a heap surface
appears. GH-first per the rewind (`gh-slice.sh` on
`test/github-actions-crashutilities`).

## Named-player tp/unstuck, online subset (0.2.12, 2026-12-16, GH-first)

Gate log: `ports/_shared/evidence/crashutilities-topup16/gate.log`. The tail
Next-slice row above was re-gated short at the unchanged pin `7ec3f5b`:
`blocked(census-propagation-drift)` stands (ENTITY_TICKING 690 -> 625, delta
exactly the 65-chunk player set; composition not redone),
`blocked(offline-playerdata-load)` stands (`native_profiles.rs:49,61` still
dedicated-server-only), `blocked(no-heap-sampling-api)` stands (SDK host grep:
0 sampling hits). The next workable Gaps rows were taken instead, quoted
verbatim in the gate log: "`tp <player>` / offline playerdata: … Only the
calling player can be teleported" and "`unstuck <name>` / overworld spawn:
no shared-spawn API; the port's safe-spot rule is the documented substitute".

Implemented minimal subset (online players only, player caller required):
`cu tp <name> <x> <y> <z> [<dimension>]` and `cu tp <name> <other>`
(upstream tree `TeleportCommand.java:23-33`, sibling `otherPlayer`), plus
`cu unstuck <name>` (`UnstuckCommand.java:22-54`). Resolution is tick-time
via the existing `online_player` lookup; defaults: no-dimension form lands
in the TARGET's current level (upstream defaults to the source level);
form `<name> <other>` lands in the other's dimension at the other's block
position (upstream would reuse the source level with the other's
coordinates — defect not reproduced). Replies: the published dim form
`Teleported <name> to <dimension> x y z`; form C upstream-exact
`Teleported <name> to x, y, z`; refusals upstream-exact
`Unable to read source player data` (`:98`), `Unable to load target players
data` (`:77`, resolved first as upstream does), `Unable to load playerdata
for <name>` (`UnstuckCommand.java:50-52`). Grammar precedence recorded: a
known dimension word first keeps the published self form; a bare unknown
word parses as the named candidate and the tick lookup refuses with the
published `Unknown dimension <word>` unless a profile is known (then the
upstream offline line); a namespaced unknown word stays `BadDimension`.
`unstuck <name>` success reuses the safe-spot substitute line; upstream's
online-branch NPE (`success` never set for online players) is not
reproduced. Offline parts stay `blocked(offline-playerdata-load)`; the
spawn part stays `blocked(no-shared-spawn-api)`; `e remove regex` stays
`blocked(regex-crate)` (a hand-rolled Java-regex subset would be a fake).

### Ladder (GH-primary hosted; CircleCI account suspended mid-slice)

TDD red first: hosted Circle ladder run `7bef5894…` (pipeline #3,
`ROUTE_DECISION backend=circle kind=ladder`) unit EXIT:101 (E0599 missing
`TeleportNamed`/`TeleportNear`/`UnstuckNamed`, E0425 missing message fns;
local red `sdk-test-red.log` exit 101, same errors). Local green: fmt clean,
clippy `-D warnings` exit 0, **62 passed** (58 baseline intact + 4 new).

Hosted full attempts (all on `test/github-actions-crashutilities`):
Circle run `76262f36…` (#5) failed at the named-tp no-dim leg (reply exact,
player fell back to y=72 — no floor at the landing spot; attempt log
`e2e-default-attempt1-falltop.log`); Circle run `44ddf79b…` (#7) failed the
same leg family but its logs are **unmirrored — the CircleCI account was
suspended mid-slice** (`403 {"message":"Your account has been suspended…"}`),
so the GH backend override was used on the same prepared branch
(`ROUTE_DECISION backend=github kind=full override=--backend`). GH run
**49690996393** failed at named unstuck (y=80: the named-tp leg's y=79 floor
is the highest safe spot in that column; attempt2 log). GH run
**49695292506** passed all named legs but failed the pre-existing
inverse-scope leg (`0, 0` decayed out of ENTITY_TICKING in the parked End
after the named End visit; attempt3 log) — fixed harness-only by restoring
the proven leg order (inverse-scope before the named legs; assertions
unchanged in all three fixes). GH run **49696859998** SUCCESS: fmt EXIT:0,
unit **62 passed** EXIT:0, clippy EXIT:0, native build EXIT:0 (released
launcher 0.2.110), e2e default PASS + EXIT:0, SELFTEST inverted FAIL +
EXIT:1. Logs mirrored in
`evidence/github-actions-probes/crashutilities/run-49696859998/` and
canonicalised into `evidence/crashutilities-topup16/` (`e2e-{default,selftest}.log`,
`sdk-{test,clippy,fmt}.log`, `native-build.log`) and `repin-7ec3f5b/`.

### In-game proof (hosted run 49696859998, exact lines)

- Named tp no-dim: `named tp no-dim: Player70708 at y=80.0 in
  minecraft:the_nether` (reply `Teleported Player70708 to
  minecraft:the_nether 10 80 10` asserted exact before it).
- Named tp with dim round-trip: `named tp dim round-trip: the_end then
  back to the_nether`.
- Named unstuck: `named unstuck: Player70708 at y=72.0` (reply
  `Sent Player Player70708 to a safe spot at 10 72 10` exact).
- Tp-near: `tp-near: reply exact, still in minecraft:the_nether`
  (`Teleported Player70708 to 10, 72, 10`).
- Refusals: `named refusals exact, player unmoved at 10.0 72.0 10.0`
  (unstuck `Unable to load playerdata for NobodyHere`; tp target
  `Unable to read source player data`; tp other `Unable to load target
  players data` — each asserted exact, position unchanged after all three).
- Inverse-scope restored green same run: `inverse scope: 0, 0 present,
  nether-only 100, 100 absent`.
- All pre-existing legs green same run (callitemclear countdown, entity
  legs, chunks substitute/faithful/byticket/dim/all-levels, blockentity
  census/find/delete + dim scope, i read/remove, i open/enderchest copied
  menus, tp refusal/Nether, self unstuck); CONTROL_GAME silent for the
  named forms (`control named tp/unstuck: no named reply without the
  package`) and the clear (5 -> 5).
- **SELFTEST=1** FAIL + EXIT:1 at the i-open leg (script order: i-open
  precedes the named legs, so the named-dim inversion sits behind it —
  recorded exactly as in 0.2.10; named fail-capability is the CONTROL_GAME
  differential plus the exact-line asserts above):
  `i open listed slot count: expected 99 diamonds, observed '3' (menu slot
  300, pre-open pin slot 0)`.
- Vision: the run exported `e2e-shots-49696859998`; the PNG (sha256
  `2a90932e1550a169ed932e214530ea33be391269a61814d80cebe13f2fcb7dbf`) was
  read-opened: a chest menu titled `Player70708's Inventory` with the
  diamond stack in the first top slot and the caller's own inventory below,
  matching the parsed slot-300 x3 assertion; PNG deleted locally after
  recording (never committed).

Artefact cleanup: GH runners ephemeral; Circle attempts' runner state
ephemeral (account suspended, nothing mirrored for #7 — recorded above);
local scratch `/tmp/opencode/cu-mirror*.log` + downloaded shots dir deleted;
no local/remote game builds were created this slice (hosted only). The
local package-build `target/horizon-mod/` output was consumed into the
deployed root `.hmod` (kept); `Cargo.lock` removed before builds and absent.
Delivered `.hmod`, evidence logs and the test branch untouched by cleanup.

Package: **0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`**
(after: 0.2.11 was 55,139 B `dfff5937...07807`, merged #2411; main head
0.2.11, 0.2.12 verified unused; Update route). Build x2 byte-identical
(`cmp` clean, deployed copy at port root, version-inside 0.2.12), check
0.2.12 `native-1/7ec3f5b.../e59da909...` EXIT:0, fits `--build 7ec3f5b`
EXIT:0. `runtime.rs` sha256
`2716c99e983113b4d373808722294087892f1d653649fe57ba572ecfc5f7d94e` (after
fmt; before this slice the 0.2.11 runtime sha was
`14afcf8c...ed55416d`).

Coverage rows for this slice: named `tp` pos/no-dim/dim/other =
`tested` (hosted default leg, exact lines); named refusals (unstuck
offline-line, source/target load failures, unmoved position) = `tested`;
offline named tp/unstuck = `blocked(offline-playerdata-load)`; spawn =
`blocked(no-shared-spawn-api)`; plain `cu chunks` counts =
`blocked(census-propagation-drift)`; `memoryCheck` =
`blocked(no-heap-sampling-api)`; `e remove regex` = `blocked(regex-crate)`;
all pre-existing legs = `tested` same run.

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

### Changelog 0.2.12

Adds the named-player forms /cu tp <name> <x> <y> <z> [<dimension>],
/cu tp <name> <other> and /cu unstuck <name> (both roots, level 2): the
named ONLINE player is teleported (to coordinates, optionally in a named
dimension, or to another online player's position) or lifted to a safe
spot, with upstream's exact success and failure lines; unknown names keep
the published Unknown dimension refusal where the self form's grammar
collides, profile-known offline names get upstream's load-failure lines,
and nobody is moved by a refused command. Offline players are not loaded
(no name-to-UUID surface on the integrated server). The self tp/unstuck
forms and all previous commands are unchanged and re-proven in game on the
new bytes via the hosted pipeline, built with the released launcher
0.2.110.

## Next slice

Re-check `blocked(census-propagation-drift)` at the next pin first (one
bylocation-vs-counts probe run; composition in the chunkcounts gate log —
do not redo it if drift persists). Otherwise gate `cu activity`
(`ActivityCommand.java:20-58`): it lists the playerdata directory's `.dat`
files by mtime against day/week/month windows
(`PlayerActivityHistory.java:29-60`) — gate a saved-player enumeration
surface (directory listing / profile-by-UUID at the then pin); if none
exists, close as `blocked(no-playerdata-listing)` with the grep cites. In
game, from a sole player, `ctl chat "/cu activity"` must list the staged
player's own name under Day and `SELFTEST=1` inverting the Day count must
FAIL EXIT:1. `memoryCheck` stays `blocked(no-heap-sampling-api)`,
`e remove regex` stays `blocked(regex-crate)`. GH-first per the rewind
(`gh-slice.sh` on `test/github-actions-crashutilities`).

## Activity gate — blocked(no-playerdata-listing) (2026-12-16, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-activity/gate.log`.
Census re-check short-quoted: pin unchanged at `7ec3f5b` since the drift
measurement, so `blocked(census-propagation-drift)` stands; composition
not redone. Merge state re-checked fresh: PR #2461 (`Update
crashutilities 0.2.12`) OPEN, registry main head 0.2.11; no bump this
slice (audit-close).

Per-part verdicts (upstream 9.0.4 @ `8ac8a963`; pin `7ec3f5b`):

- Upstream `cu activity` (`ActivityCommand.java:20-58`) counts/lists the
  saved players whose `players/data/*.dat` file mtimes fall in the
  day/week/month windows (`PlayerActivityHistory.java:29-60`: directory
  listing, `.old`/non-`.dat` skipped, UUID from filename resolved via the
  profile cache, nested day ⊂ week ⊂ month buckets).
- The per-UUID pieces exist at the pin: `player_last_played(uuid)` is
  exactly the saved-file mtime in ms (`native_player_last_played.rs:27-44`)
  and `profile_by_uuid(uuid)` resolves online-or-usercache names
  (`host/players.rs:113`). Both are keyed by a UUID the caller must
  already know.
- The enumeration does not: SDK grep for directory listing / playerdata
  enumeration = 0 hits, and no host method returns the saved UUID set.
  `server_whitelist()` (`host/players.rs:192`) enumerates whitelist.json
  only — empty on client/integrated servers — and online/ban lists are
  disjoint subsets. Composing those would silently drop every departed,
  non-whitelisted saved player from the counts: a fake population, not
  upstream's.

Verdict: **not landed — `blocked(no-playerdata-listing)`**. No code
changed, no version bump: the delivered package is byte-identical 0.2.12
(57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`,
recomputed this slice). Re-check trigger: a pin exposing saved-player
enumeration (a saved-UUID list or a `players/data` listing); then land
`activity` with the Day listing parsed exact in game and `SELFTEST=1`
inverting the Day count.

Coverage rows for this slice: `activity` =
`blocked(no-playerdata-listing)` (gate above); all pre-existing legs
(named tp/unstuck included) = `tested` (hosted run below, same bytes);
plain `cu chunks` counts = `blocked(census-propagation-drift)` unchanged;
offline reads = `blocked(offline-playerdata-load)` unchanged;
`memoryCheck` = `blocked(no-heap-sampling-api)` unchanged; `e remove
regex` = `blocked(regex-crate)` unchanged; Curios =
`blocked(curios-inventory)` unchanged.

### Standing-legs re-proof on the unchanged bytes (GH-primary hosted)

Hosted run **49699489076** SUCCESS (`ROUTE_DECISION backend=github
kind=full` — the route probe detected the suspended CircleCI token:
"circle token invalid/suspended -> GH") on
`test/github-actions-crashutilities` @ `11a00490fc94b1d8cc59b898fe4b6bf50dd7686f`
(gh-slice prepare/dispatch/watch-bg/await/mirror): fmt EXIT:0, unit
**62 passed** EXIT:0 (baseline intact, no new tests — no expressible
production change), clippy EXIT:0, native build EXIT:0 (released launcher
0.2.110), e2e default PASS + EXIT:0, SELFTEST inverted FAIL + EXIT:1 —
`i open listed slot count: expected 99 diamonds, observed '3' (menu slot
300, pre-open pin slot 0)`. Exact lines same run: `named tp no-dim:
Player18650 at y=80.0 in minecraft:the_nether`; `named unstuck:
Player18650 at y=72.0`; `named refusals exact, player unmoved at 10.0
72.0 10.0`. Logs mirrored in
`evidence/github-actions-probes/crashutilities/run-49699489076/` and
canonicalised into `evidence/crashutilities-activity/e2e-{default,selftest}.log`
and `repin-7ec3f5b/`.

Vision: the run exported `e2e-shots-49699489076`; the PNG (sha256
`434c11505d0e8ee1628760d3e7600efdfdf897ddb25bee93919ef7e6a929bb3c`) was
read-opened: a chest menu titled `Player18650's Inventory` with the
diamond stack in the first top slot and the caller's own inventory below,
matching the parsed slot-300 x3 assertion; PNG deleted locally after
recording (never committed).

Artefact cleanup: GH runner ephemeral; no local/remote game builds or
export caches were created this slice (hosted only; no
`~/.cache/horizon-e2e/7ec3f5b/crashutilities*` entry, port `target/`
untouched since the 0.2.12 cleanup). Delivered `.hmod`, evidence logs and
the test branch untouched by cleanup. Port `AGENTS.md` GH-primary pointer
preserved untouched (not edited this slice).

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Next slice

Re-check the three pin-gated blocks at the next pin in one gate sweep
before any other work: `blocked(census-propagation-drift)` (one
bylocation-vs-counts probe run; composition in the chunkcounts gate log —
do not redo it if drift persists), `blocked(no-playerdata-listing)`
(enumeration surface for `cu activity`; then land it with the Day listing
parsed exact and SELFTEST inverting the Day count), and
`blocked(offline-playerdata-load)` (integrated-server `profile_by_name`
or a saved-player-by-name surface; then offline `i read` for
profile-known names). Every upstream command family now carries a
landed or precisely-blocked verdict, so if the pin is unchanged this
slice is an audit-close with no workable row: record the unchanged-byte
sha proof and stop. `memoryCheck` stays `blocked(no-heap-sampling-api)`
and `e remove regex` stays `blocked(regex-crate)` until their surfaces
appear. GH-first per the rewind (`gh-slice.sh` on
`test/github-actions-crashutilities`).

## Pin-gated top-up re-check at 7ec3f5b (2026-12-18, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup18/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`),
so the tail `## Next slice`'s three pin-gated blocks were re-checked in one sweep with
fresh exact greps before any other work; every upstream command family already carries a
landed or precisely-blocked verdict, so there is no workable row and this slice is the
audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds
  and propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625
  fn rebuild(..)`, `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The
  recorded same-pin measurement (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk
  player_simulation set, FULL 112 exact) was not redone (notes rule: do not redo the
  composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name`
  :168, `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|playerdata|player_data|saved_player`) has 4 hits, all by-UUID data
  access, none enumerating. `server_whitelist` is whitelist.json only (empty on an
  integrated server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name`
  still return None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`),
  and `usercache.json` is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang
  (wrong semantics for a staged offline player). Saved files are readable by UUID, never
  resolved from a name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` and `e remove regex` stays
`blocked(regex-crate)`; no jar-derived family was added (no crashutilities jar remains in
the tree), so the recorded upstream census stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50196863641** (`ROUTE_DECISION backend=sengi kind=full
  runner_label=sengi-basic-4-ubuntu-2404`): never left the queue (sengi capacity);
  cancelled after ~4 h without starting. No evidence.
- Run **50228760183** (`ROUTE_DECISION backend=groundbox kind=full
  runner_label=groundbox-2vcpu-ubuntu-2404`): ladder **SUCCESS** (fmt, unit 62 passed,
  clippy 0 warnings, package x2 byte-identical, check EXIT:0, fits EXIT:0) and e2e
  default **PASS + EXIT:0**; the inverted SELFTEST leg failed as designed on all three
  attempts (FAIL ... EXIT:1), but the e2e job concluded failure because the workflow
  recognises an inversion by the marker `(selftest, must fail)` and this port's `fail()`
  did not print it.
- **Harness-only fix (not packed):** `tools/e2e.sh` `fail()` now appends
  `(selftest, must fail)` for `SELFTEST=1` (and `(selftest: must fail)` for a family
  name), matching the template contract. No assertion changed; e2e.sh is not packed, and
  the package rebuilt byte-identical.
- Run **50231033736** (groundbox, same bytes): ladder SUCCESS; default e2e red at
  `blockentity scoped census: expected 'minecraft:chest Count 1', observed '<none>'`
  with only 289 End chunks loaded (the same bytes passed that leg in 50228760183) -
  kept as attempt evidence, not a product regression.
- Run **50232085261** (`ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04`,
  run on ubuntu-24.04): **SUCCESS** - ladder green (fmt EXIT:0; unit **62 passed**,
  0 failed; clippy EXIT:0, 0 warnings; package build x2 byte-identical; `check` EXIT:0;
  `fits --build 7ec3f5b` EXIT:0 `7ec3f5b made for`) and e2e green: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300,
  pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted
build1 = build2 = delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1).
Registry: main head 0.2.12 (ours), no open PR/MR; 0.2.13 stays unused for the next
product change.

Visual: screenshots read-open 1 frame(s), sha256 d6a3d889d6b67fc9d5573383fd083b7c26c9e2331aa7279749a9686375110d03, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=50232085261); single backend: no other backend tried (the sengi/groundbox attempts are GitHub Actions runner labels, not another CI backend)

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50232085261 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Next slice

Re-check the three pin-gated blocks at the next pin in one sweep (census drift, playerdata
listing, offline playerdata) before any other work; all three stand at 7ec3f5b with the exact
greps recorded above. If a surface appears, land it: `cu activity` with the Day listing parsed
exact and SELFTEST inverting the Day count, or offline `i read` for profile-known names with the
snapshot slots asserted. `memoryCheck` and `e remove regex` stay blocked until their surfaces
appear. GH-first (`gh-slice.sh` on `test/github-actions-crashutilities`).

## Pin-gated top-up re-check at 7ec3f5b (2026-12-19, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup19/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (host heap/memory-sampling grep: 0 hits) and
`e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added (the 9.0.4 jar in
`licence-cache` is the recorded census: 121 files, 92 classes), so the recorded upstream census
stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Green run **50438369912** (`ROUTE_DECISION backend=github kind=full
  runner_label=ubuntu-24.04`): ladder SUCCESS (fmt EXIT:0; unit **62 passed**, 0 failed; clippy
  EXIT:0, 0 warnings; package build x2 byte-identical; `check` EXIT:0; `fits --build 7ec3f5b`
  EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default **PASS + EXIT:0**, inverted SELFTEST
  **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.
- The run queued 34 min behind the wave (the watcher's 1800 s stall threshold was raised to 3 h,
  then it started and completed). Seven hosted attempts precede the green one, every failure at a
  pre-existing leg and fixed harness-only with assertions unchanged:
  - 50424664211: restage drift (2 ambient item entities appeared after the kill).
  - 50426888324: restage capture bug (the `restage()` helper captured ctl replies; the count
    really was 5) plus the same drift.
  - 50427989423: the cow control died during the run.
  - 50429530397: the scoped blockentity census reply lagged past the fixed 30-tick window.
  - 50433490516: the cow restage's own leather/beef drops polluted the item count.
  - 50435692737: the cow died during the 2-second countdown -> `7 Items cleared`.
  Harness fixes (`tools/e2e.sh`, not packed): bounded restage retry with entity diagnostics;
  kill the cow first and clear its drops before summoning the control set back;
  `Invulnerable:1b,PersistenceRequired:1b` on the cow; a bounded poll for the scoped census.
  The package rebuilt byte-identical through all of it.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 5a6a4f83124d80cf7211739f1403f19255155b5e4a0af61ecaa39ae041d40cc0, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=50438369912); single backend: no other backend ran (sengi refused credits-exhausted, groundbox capacity, both no queued job created)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50438369912`) showed the chest menu
titled `Player42433's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50438369912 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (host heap/memory-sampling grep: 0 hits) and
`e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added (the 9.0.4 jar in
`licence-cache` is the recorded census: 121 files, 92 classes), so the recorded upstream census
stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50961380476** (push trigger; `ROUTE_DECISION backend=github kind=full` was printed by the
  dispatch probe but admission refused it circuit-open, so the branch push trigger ran it): ladder
  SUCCESS (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2
  byte-identical; `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0); e2e red at the pre-existing
  `blockentity scoped census: expected 'minecraft:chest Count 1', observed '<none>'` leg. A rerun
  of the failed job repeated the same observation on the same bytes.
- Run **50970799550** (harness: bounded re-issue x5 of the scoped census): same leg still silent
  across 5 issues / 500 ticks; ladder green. Not a product regression: the same bytes passed that
  leg in 50438369912 and in the green run below.
- **Harness-only fix (not packed, assertions unchanged):** the scoped census answers once at the
  next tick and the handler is silent when that one live read is empty or the player ref is stale
  (`be_census_reply` None for an empty set; `name()` guard), so a poll alone can never see a reply
  after the Nether round-trip. `tools/e2e.sh` now re-issues the command a bounded number of times
  and prints read diagnostics (unscoped census + scoped find at the same moment) on failure.
- Green run **50977367356** (`ROUTE_DECISION backend=github kind=full`; push trigger on
  ubuntu-24.04): ladder SUCCESS (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0
  warnings; package build x2 byte-identical; `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0
  `7ec3f5b  made for`) and e2e SUCCESS: default **PASS + EXIT:0**, inverted SELFTEST **FAIL +
  EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.
  The scoped census answered on issue 1 (`minecraft:chest Count 1`).

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 90c9fc9b1af5ba27131eb12740d9435bd506da91733e1482397fa6ec95122e62, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full from the dispatch probe, admission circuit-open so run 50977367356 came from the test-branch push trigger on ubuntu-24.04); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50977367356`) showed the chest menu
titled `Player51814's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50977367356 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, re-gate sweep, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22b/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (host heap/memory-sampling grep: 0 hits) and
`e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added (the 9.0.4 jar in
`licence-cache` is the recorded census: 121 files, 92 classes), so the recorded upstream census
stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50981248041** (`ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404`;
  Sengi is a managed GitHub Actions runner label, not another CI backend): ladder SUCCESS
  (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical;
  `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 47bd44ecf1b9f4b9cd29464e7c6ca6c29bf653dbbea373e82bd56c1790854eb4, verdict recorded, PNGs deleted
CI: backend=sengi (ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404 run=50981248041); single backend: no other backend tried (sengi is a GitHub Actions managed runner label, not another CI backend)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50981248041`) showed the chest menu
titled `Player13706's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50981248041 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, next re-gate sweep, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22c/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (host heap/memory-sampling grep: 0 hits) and
`e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added (the 9.0.4 jar in
`licence-cache` is the recorded census: 121 files, 92 classes), so the recorded upstream census
stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50985802137** (`ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404`;
  Sengi is a managed GitHub Actions runner label, not another CI backend) on
  `test/github-actions-crashutilities` @ `cc4f7d55cd5c1c93b9085a83f7f8d12732e5b1de`: ladder SUCCESS
  (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical;
  `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 8d4a55149dde405458b971aa01cfe13e90acc0e58db0086c51f977185fc6ea37, verdict recorded, PNGs deleted
CI: backend=sengi (ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404 run=50985802137); single backend: no other backend tried (sengi is a GitHub Actions managed runner label, not another CI backend)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50985802137`) showed the chest menu
titled `Player73309's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50985802137 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, next re-gate sweep after topup22c, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22d/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits; the broader pattern's one match was the word "cheap" in a diagnostics doc
comment) and `e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added (the
9.0.4 jar in `licence-cache` is the recorded census: 121 files, 92 classes), so the recorded
upstream census stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50988048786** (`ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04`) on
  `test/github-actions-crashutilities` @ `b2df0d7099d0b8d45bbb4d613f0c65decd52f768`: ladder SUCCESS
  (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical;
  `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 0b5d9df10c166733bfc1b5476bdc816756f97228b3054bf0775d0e173ae74926, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=50988048786); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50988048786`) showed the chest menu
titled `Player97498's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50988048786 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,verification-before-completion; BeautifulRust/rust-best-practices

## Next slice

Re-check the three pin-gated blocks at the next pin in one sweep (census drift, playerdata
listing, offline playerdata) before any other work; all three stand at 7ec3f5b with the exact
greps recorded above. If a surface appears, land it: `cu activity` with the Day listing parsed
exact and SELFTEST inverting the Day count, or offline `i read` for profile-known names with the
snapshot slots asserted. `memoryCheck` and `e remove regex` stay blocked until their surfaces
appear. GH-first (`gh-slice.sh` on `test/github-actions-crashutilities`).

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, next re-gate sweep after topup22d, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22e/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits; the broader pattern's only matches were chunk-sampling prose in `levels.rs`) and
`e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added (the 9.0.4 jar in
`licence-cache` is the recorded census: 121 files, 92 classes), so the recorded upstream census
stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50992459179** (`ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404`;
  Sengi is a managed GitHub Actions runner label, not another CI backend) on
  `test/github-actions-crashutilities` @ `05c1afb08cdd782934001610dd5530d145244110`: ladder SUCCESS
  (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical;
  `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 91d97c8669e8628a781dc4a89dfad550d8b809e0267904c72a6c96d51c04d0c8, verdict recorded, PNGs deleted
CI: backend=sengi (ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404 run=50992459179); single backend: no other backend tried (sengi is a GitHub Actions managed runner label, not another CI backend)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50992459179`) showed the chest menu
titled `Player96823's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50992459179 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, next re-gate sweep after topup22e, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22f/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. The propagation source still rebuilds and
  propagates its snapshot per read: `crates/horizon-client/src/ticket_levels.rs:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits) and `e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added
(the 9.0.4 jar in `licence-cache` is the recorded census: 121 files, 92 classes), so the recorded
upstream census stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **50996677534** (`ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04`; manual
  `gh workflow run` on the prepared branch `test/github-actions-crashutilities` @
  `b859bc9575f5e0010a531a69ae5a5d71800f57e5` after the helper resolved a concluded run on
  re-dispatch): ladder SUCCESS (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0
  warnings; package x2 byte-identical; `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0
  `7ec3f5b  made for`) and e2e SUCCESS: default **PASS + EXIT:0**, inverted SELFTEST **FAIL +
  EXIT:1** with the marker: `FAIL: i open listed slot count: expected 99 diamonds, observed '3'
  (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.
- Attempt **50995247284** (`ROUTE_DECISION backend=sengi kind=full
  runner_label=sengi-basic-4-ubuntu-2404`): ladder green, e2e red at the pre-existing
  `blockentity scoped census: expected 'minecraft:chest Count 1', observed '<none>'` leg (5
  bounded re-issues, 289-chunk End set; the same bytes passed it in 50992459179 and in the green
  run above) - kept as attempt evidence under
  `evidence/crashutilities-topup22f/attempt1-50995247284/`, not a product regression.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 c10f600322ce0a953e5720bba6c1ac6a793f4103feccc290fce1708a70ad2ee5, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=50996677534); single backend: no other CI backend tried (the first dispatch ran on the sengi managed GitHub runner label, run 50995247284, red at the pre-existing blockentity scoped-census flake; the retry ran GitHub-hosted)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-50996677534`) showed the chest menu
titled `Player13734's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 50996677534 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, re-gate pass topup22g, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22g/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. `crates/horizon-client/src/ticket_levels.rs` still
  rebuilds and propagates its snapshot per read: `:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main (`game/interface/dedicated/mod.rs:1842-1843`).
  `Profiles::resolve_name` asks Mojang (wrong semantics for a staged offline player). Saved files
  are readable by UUID, never resolved from a name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits) and `e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added
(the 9.0.4 jar in `licence-cache` is the recorded census: 121 files, 92 classes), so the recorded
upstream census stands.

### Hosted pipeline (GH Actions workflow on a sengi managed runner; ROUTE_DECISION quoted)

- Run **51000251154** (`ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404`;
  Sengi is a managed GitHub Actions runner label, not another CI backend) on
  `test/github-actions-crashutilities` @ `b859bc9575f5e0010a531a69ae5a5d71800f57e5`: ladder SUCCESS
  (fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical;
  `check` EXIT:0; `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 3991eb94868f7e97606da72cf062668900f28b1a7d212e618113a7f02a1c3f3f, verdict recorded, PNGs deleted
CI: backend=sengi (ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404 run=51000251154); single backend: no other backend tried (sengi is a GitHub Actions managed runner label, not another CI backend)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51000251154`) showed the chest menu
titled `Player42896's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 51000251154 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, re-gate pass topup22h, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22h/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. `crates/horizon-client/src/ticket_levels.rs` still
  rebuilds and propagates its snapshot per read: `:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main (`game/interface/dedicated/mod.rs:1842-1843`).
  `Profiles::resolve_name` asks Mojang (wrong semantics for a staged offline player). Saved files
  are readable by UUID, never resolved from a name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits) and `e remove regex` stays `blocked(regex-crate)` (the pin lock carries regex
1.13.2 only as Horizon's own transitive dependency; R9 allows a port only horizon-mod-api, and a
hand-rolled Java-regex subset would be a fake); no jar-derived family was added (the 9.0.4 jar in
`licence-cache` is the recorded census: 121 files, 92 classes), so the recorded upstream census
stands.

### Hosted pipeline (GH Actions workflow on a GitHub-hosted runner; ROUTE_DECISION quoted)

- Run **51002980712** (`ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04`;
  admission `github-ok` at running 21/20 while groundbox was quota-exhausted and CircleCI's token
  suspended) on `test/github-actions-crashutilities` @
  `e44669b6ae489e449e2ef9b1840623635436fc60`: ladder SUCCESS (fmt EXIT:0; unit **62 passed**,
  0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical; `check` EXIT:0;
  `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 4a38d0e3aa23d920356939d775792ad1b42dfb5cbb2da1a2ca236d45369e5248, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=51002980712); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51002980712`) showed the chest menu
titled `Player82792's Inventory` with the diamond stack x3 in the first top slot and the caller's
inventory below, matching the parsed slot-300 x3 assertion (pre-open pin slot 0); the PNG was
deleted locally after the verdict (manifest kept).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 51002980712 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, re-gate pass topup22i, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup22i/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. `crates/horizon-client/src/ticket_levels.rs` still
  rebuilds and propagates its snapshot per read: `:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:49`, `:61`), and `usercache.json`
  is loaded only by the dedicated-server main
  (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks Mojang (wrong
  semantics for a staged offline player). Saved files are readable by UUID, never resolved from a
  name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits) and `e remove regex` stays `blocked(regex-crate)`; no jar-derived family was added
(the 9.0.4 jar in `licence-cache` is the recorded census: 121 files, 92 classes), so the recorded
upstream census stands.

### Harness-only hardening (not packed; assertions unchanged)

Four hosted attempts before the green one red at the same pre-existing leg
(`blockentity scoped census: expected 'minecraft:chest Count 1', observed '<none>'`): sengi-labeled
51006223111 and GitHub-hosted 51008134901, 51011150093, 51016421513; the identical harness bytes
(d1d25e37) passed that leg in 51002980712. The scoped census answers once at the next tick and the
handler is silent when that one live read is empty, so the bounded re-issue alone could not see a
reply. `tools/e2e.sh` now re-enters the End between up to three rounds of the bounded 5x5 re-issue
loop, and its failure diagnostics also read the staged chest/furnace blocks (`ctl block`). The
assertion (`minecraft:chest Count 1`; SELFTEST inverts it to 2) is unchanged. The harness is not
packed: the package rebuilt byte-identical.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Run **51021787548** (`ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04`) on
  `test/github-actions-crashutilities` @
  `a0d226402896647dec16a7a09061327ede6a13ad`: ladder SUCCESS (fmt EXIT:0; unit **62 passed**,
  0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical; `check` EXIT:0;
  `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default
  **PASS + EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.
  The scoped census leg answered on issue 1 round 1.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 stays unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 62d051ea50f5b436ea5eb3352679e099e40f3defe1f3e16def4edc419891d7f6, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=51021787548); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51021787548`) showed the chest menu
titled `Player67428's Inventory` with the diamond stack x3 in the first top slot, the caller's
inventory below and the `Offhand`/`Armor`/`Inventory` read headers in chat, matching the parsed
slot-300 x3 assertion (pre-open pin slot 0); the PNG was deleted locally after the verdict (manifest
and verdict kept in `evidence/crashutilities/shots-51021787548/`).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 51021787548 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Pin-gated top-up re-check at 7ec3f5b (2026-12-22, re-gate pass topup23, audit close, no bump)

Gate log: `ports/_shared/evidence/crashutilities-topup23/gate.log`. Pin unchanged
(`ports/_shared/pins/horizon-7ec3f5b` = `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`), so the tail
`## Next slice`'s three pin-gated blocks were re-checked in one sweep with fresh exact greps
before any other work; every upstream command family already carries a landed or precisely
blocked verdict, so there is no workable row and this slice is the audit close its notes predicted.

### Three pin-gated blocks (fresh greps at 7ec3f5b)

- `blocked(census-propagation-drift)` **stands**. `crates/horizon-client/src/ticket_levels.rs` still
  rebuilds and propagates its snapshot per read: `:625 fn rebuild(..)`,
  `:609 self.fields.propagate()`, `:630 self.fields.propagate()`. The recorded same-pin measurement
  (ENTITY_TICKING 690 -> 625, delta exactly the 65-chunk player_simulation set, FULL 112 exact) was
  not redone (notes rule: do not redo the composition while drift persists).
- `blocked(no-playerdata-listing)` **stands**. SDK host
  `horizon-mod-vocab/src/host/players.rs` exposes saved-player access by UUID only
  (`server_player_inventory` :58, `profile_by_uuid` :113, `offline_player_data` :121,
  `set_offline_player_data` :128, `create_offline_player_data` :155, `profile_by_name` :168,
  `server_whitelist` :192, `player_last_played` :209); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has 4 hits, all by-UUID
  data access, none enumerating. `server_whitelist` is whitelist.json only (empty on an integrated
  server), so no saved-UUID set can be obtained for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `profile_by_uuid`/`profile_by_name` still return
  None off a dedicated server (`game/modding/native_profiles.rs:45`/`:57`, the
  `is_dedicated_server` guards at `:49`/`:61`), and `usercache.json` is loaded only by the
  dedicated-server main (`game/interface/dedicated/mod.rs:1842-1843`). `Profiles::resolve_name` asks
  Mojang (wrong semantics for a staged offline player). Saved files are readable by UUID, never
  resolved from a name.

`memoryCheck` stays `blocked(no-heap-sampling-api)` (word-boundary heap/memory-sampling grep over
`host/`: 0 hits) and `e remove regex` stays `blocked(regex-crate)` (regex is in the pin lock only as
Horizon's own transitive dependency; R9 allows a port only horizon-mod-api); no jar-derived family
was added (the 9.0.4 jar in `licence-cache` re-derived: 121 files, 92 classes), so the recorded
upstream census stands.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

- Attempt **51038432035** (`ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404`;
  Sengi is a managed GitHub Actions runner label, not another CI backend) on
  `test/github-actions-crashutilities` @ `8adaf2d925d8ef0a5a19efb443c032b21386b8ee`: ladder
  SUCCESS; e2e default leg red at the pre-existing blockentity scoped-census flake
  (`FAIL: blockentity scoped census: expected 'minecraft:chest Count 1', observed '<none>'`).
  Diagnostics: the player came back to the End at `0.5 62.0 0.5` and `[3,64,0]`/`[4,64,0]`/`[5,64,0]`
  all read `minecraft:air` - the parked End level lost the staged block state across the Nether
  round-trip, so the one live census read was empty. The harness bytes are identical to the last
  green run (51021787548) and the unscoped census (`minecraft:chest Count 2`) plus the find/delete
  legs passed before it: not a product regression. Kept as attempt evidence
  (`evidence/crashutilities-topup23/attempt1-51038432035-verdict.txt`); its frame was read-open and
  deleted.
- Run **51040240314** (same backend/label) on the same branch: ladder SUCCESS (fmt EXIT:0; unit
  **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical; `check` EXIT:0;
  `fits --build 7ec3f5b` EXIT:0 `7ec3f5b  made for`) and e2e SUCCESS: default **PASS + EXIT:0**,
  inverted SELFTEST **FAIL + EXIT:1** with the marker:
  `FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **unchanged 0.2.12, 57,632 B, sha256
`350dd904621c1c2373d2f00c339c6af8e2d1cb0831f69bfcd7254076e04f65a1`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR (GitHub `gh pr list` empty; GitLab 89912220 and 90061841 both `[]`); 0.2.13 stays
unused for the next product change.

Visual: screenshots read-open 1 frame(s), sha256 7aacf596eff8fbcfde1f0eff1547d37fe6dfbfe61ef8d1854d6702f33e9eb6bd, verdict recorded, PNGs deleted
CI: backend=sengi (ROUTE_DECISION backend=sengi kind=full runner_label=sengi-basic-4-ubuntu-2404 run=51040240314); single backend: no other backend tried (sengi is a GitHub Actions managed runner label, not another CI backend)

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51040240314`) showed the chest menu
titled `Player25841's Inventory` with the diamond stack x3 in the first top slot, the caller's
inventory below and the earlier `i read` block (Offhand/Armor/Inventory headers,
`[0] minecraft:diamond`) in chat behind it, matching the parsed slot-300 x3 assertion (pre-open pin
slot 0); the PNG was deleted locally after the verdict (manifest kept in
`evidence/crashutilities/shots-51040240314/`).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| every landed command family | `tested` in the same hosted run 51040240314 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## c666da0 re-cut + three-block re-gate (2026-12-23, topup24, evidence-only, no family landed)

Gate log: `ports/_shared/evidence/crashutilities-topup24/gate.log`. Campaign pin is now Horizon
`c666da0ce8ba97d5542e9d321d40f9df10455e29` + horizon-mixins
`4b21053b491513f3991272cca1898e39889de06c` (launcher 0.2.114, game 26.3; 26.4 deferred). This is
the mandatory re-cut slice: `repin-port.sh crashutilities --check` exit 0, then
`--bump patch --apply` moved `[native] horizon`/`mixins` to c666da0/4b21053b, restaged
`.horizon/sdk/` from `ports/_shared/sdk/c666da0/`, removed the retired `0b14f8a` cache, and bumped
the port to **0.2.13** (horizon-mod.toml and Cargo.toml). `tools/e2e.sh`'s default `CTL` moved from
`horizon-7ec3f5b` to `horizon-c666da0`.

Gate: `licence-gate.py crashutilities` exit 0 (MIT, dispatchable); `dispatch-gate.py crashutilities`
exit 0 (registry: OURS on main, publish an Update). Registry at gate: main head **0.2.12** (ours),
no open PR/MR, so 0.2.13 is unused and this slice publishes nothing.

### Three pin-gated blocks (fresh greps at c666da0)

- `blocked(census-propagation-drift)` **stands**. `crates/horizon-client/src/ticket_levels.rs` still
  rebuilds and propagates its snapshot per read: `:689 fn rebuild(..)`, `:673` and `:694
  self.fields.propagate()`, call sites `:665 self.rebuild(new, ..)` and `:744
  self.rebuild(sources, false)`. The recorded same-pin measurement (ENTITY_TICKING 690 -> 625,
  delta exactly the 65-chunk player_simulation set, FULL 112 exact) was not redone (notes rule: do
  not redo the composition while drift persists); no consistency guarantee appeared.
- `blocked(no-playerdata-listing)` **stands**. SDK host `horizon-mod-vocab/src/host/players.rs`
  still exposes saved-player access by UUID only (`offline_player_data` :179,
  `set_offline_player_data` :186, `create_offline_player_data` :213); the enumeration grep
  (`read_dir|list_dir|saved_player|playerdata|player_data`) over `host/` has only those by-UUID
  hits. The c666da0 additions are all by-UUID or dedicated-server-only:
  `server_player_inventory`, `offline_player_statistics`, `server_move/take/give_inventory_stack`,
  `whitelist_add/remove`, `server_whitelist`, `server_ban_list`, `player_last_played`. No
  saved-UUID set exists for `cu activity`.
- `blocked(offline-playerdata-load)` **stands**. `game/modding/native_profiles.rs`:
  `profile_by_uuid` :45 and `profile_by_name` :57 return None off a dedicated server
  (`if !self.is_dedicated_server()` :49/:61). New at c666da0: the integrated server also installs
  `usercache.json` (`game/interface/dedicated/mod.rs` `install_user_cache` /
  `load_integrated_user_cache`), but the mod-visible lookups stay dedicated-only, so a name still
  cannot resolve to a UUID on the integrated server; saved files stay readable by UUID, never
  resolved from a name.

`memoryCheck` stays `blocked(no-heap-sampling-api)`: the word-boundary `heap|memory` grep over
`host/` returned only unrelated doc prose (e.g. `levels.rs:325,336,348`), no heap or
memory-sampling method. `e remove regex` stays `blocked(regex-crate)`: Cargo's only dependency is
`horizon-mod-api` (R9). No jar-derived family was added (the 9.0.4 jar census stands).

### Newly workable family found (next slice, not landed here)

`unstuck <name>` to the world spawn is no longer blocked: `LevelRef::respawn_data`
(`host/levels.rs:913`) is the world spawn and `LevelRef::set_respawn_data` (`:1496`) is
`/setworldspawn`. The handle is absent from the c666da0 added list in the surface diff, so
`blocked(no-shared-spawn-api)` is a stale row, not a new-pin win. In game: bury the named online
player, `ctl chat "/cu unstuck <name>"`, assert the parsed position equals
`ctl command "setworldspawn x y z"`'s spawn (set a known spawn first), and `SELFTEST=1` inverting
the expected y must FAIL with `EXIT:1`.

### Harness adaptations (not packed; assertions kept explicit)

- c666da0 unloads every chunk of a parked level once the player leaves (measured run 51354344543:
  Overworld/Nether sections read 0 loaded). The parked census legs now force-load their exact
  coordinates with `/forceload` for the leg and release them after; a forced chunk makes its level
  tick, and level-bound writes at `ServerTickEnd` then run with another level in place
  (runs 51358194345, 51364264143, 51369627571: the block-entity delete and the item-clear countdown
  failed while a force was active).
- The dim-scope census re-stages its chest/furnace in the place and the player reads it in place;
  the dimension argument is proved by non-leak (a read of another level never lists this level's
  chest). Staged End block entities did not survive the parked round-trip even after `save-all`
  (runs 51391933882, 51399545227, 51403980126).
- A just-forced chunk's propagated status word is not stable at a parked level
  (`ticket_levels.rs:770-773`; run 51379022299), so the inverse-scope read accepts the chunk under
  ENTITY_TICKING, BLOCK_TICKING or FULL, and a parked level's player-ticket / empty sections are
  recorded observations, not assertions.

### Hosted pipeline (GH-primary; ROUTE_DECISION quoted)

Run **51410520499** (`ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04`) on
`test/github-actions-crashutilities` @ `258cd1e068bba57e8d6d6000305afb3ecd931c21`: ladder SUCCESS
(fmt EXIT:0; unit **62 passed**, 0 failed; clippy EXIT:0, 0 warnings; package x2 byte-identical;
`check` EXIT:0 `crashutilities 0.2.13 (native-mod, format
native-1/c666da0ce8ba97d5542e9d321d40f9df10455e29/4b21053b491513f3991272cca1898e39889de06c, for
26.3)`; `fits --build c666da0` EXIT:0 `c666da0  made for`) and e2e SUCCESS: default **PASS +
EXIT:0**, inverted SELFTEST **FAIL + EXIT:1** with the marker
`FAIL: i open listed slot count: expected 99 diamonds, observed '3' (menu slot 300, pre-open pin slot 0) (selftest, must fail)`.

Package: **0.2.13, 57,907 B, sha256
`38e9c9bd6d1c8f7194c0898383e6429b21596e8604d485639a6f0bcde0381af3`** (hosted build1 = build2 =
delivered; `check` and `fits` EXIT:0; `verify-sdk-package` 1/1). Registry: main head 0.2.12 (ours),
no open PR/MR; 0.2.13 is built and delivered here, not published.

Visual: screenshots read-open 1 frame(s), sha256 2c95b71d05a7434e09f3e4bda1b3df2eddd83d8280946a30bd96383f377b2908, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 run=51410520499); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51410520499`) showed the chest menu
titled `Player46789's Inventory` with the diamond stack x3 in the first top slot, the caller's
inventory below and the `Offhand`/`Armor`/`Inventory` read headers with `[0] minecraft:diamond` in
chat behind it, matching the parsed slot-300 x3 assertion (pre-open pin slot 0, post-edit [1]); the
PNG was deleted locally after the verdict (`evidence/crashutilities/shots-51410520499/` keeps the
manifest and the verdict).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` (gate above) |
| `cu activity` | `blocked(no-playerdata-listing)` (gate above) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (gate above) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` |
| `e remove regex` | `blocked(regex-crate)` |
| `unstuck <name>` to the world spawn | workable, not landed (next slice) |
| every landed command family | `tested` in the same hosted run 51410520499 (default PASS + inverted SELFTEST) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Next slice

Land `unstuck <name>` (and the self form) on the world spawn that `LevelRef::respawn_data` now
exposes: `blocked(no-shared-spawn-api)` is stale at c666da0. Red first in game: set a known spawn
with `ctl command "setworldspawn 20 70 20"`, bury the named online player, `ctl chat "/cu unstuck
<name>"`, assert the parsed position is `20 70 20` (the current safe-spot substitute would answer
the column top instead), and `SELFTEST=1` inverting the expected y must FAIL with `EXIT:1`. Keep
the safe-spot fallback only for a column with no spawnable spot, and record the message change
(upstream `Sent Player <name> to Spawn`).

## Unstuck to the world spawn (0.2.14, 2026-12-23, GH-primary)

Gate log: `ports/_shared/evidence/crashutilities-topup25/gate.log`. The tail
`## Next slice` row was gated at c666da0: `LevelRef::respawn_data`
(`host/levels.rs:913`) is the world spawn and `LevelRef::set_respawn_data`
(`:1496`) is `/setworldspawn`, so `blocked(no-shared-spawn-api)` was stale, not
a new-pin win (the handle is absent from the c666da0 surface diff). Registry
read before the bump: main head 0.2.13, no open PR, so 0.2.14 is unused
(Update route).

Implemented: `cu unstuck` and `cu unstuck <name>` send the player to the
world spawn - `LevelRef::respawn_data` on the Overworld handle, landed with
`EntityRef::teleport_to_level` at `[x+0.5, y, z+0.5]` (block-centred, the
centring the safe-spot form used) - and report upstream's exact
`Sent Player <name> to Spawn`. The safe-spot scan stays only as the fallback
for a world whose spawn read is `None` (client, stale handle, before the spawn
exists), with its published message unchanged. Pure rules
`spawn_destination`/`spawned_message` in `src/runtime.rs`; the two help lines
now describe the spawn form. Recorded deviation: `RespawnData` carries no
dimension, so the port lands the player in the Overworld (where Horizon keeps
the one world spawn); `/setworldspawn` run from another level moves the
position but that recorded dimension is invisible to the mod API.

### Ladder (GH-primary hosted; final run 51436155216)

| step | result | log |
|---|---|---|
| unit | **64 passed**, 0 failed (62 baseline + 2 spawn) | `unit.log` (red: run 51428388863, EXIT:101) |
| clippy | EXIT:0, 0 warnings | `clippy.log` |
| fmt | EXIT:0 | `fmt.log` |
| build x2 | byte-identical, `cmp` clean | `package-build.log`, `package-2.log` |
| check | 0.2.14 `native-1/c666da0.../4b21053b...`, EXIT:0 | `package-check.log` |
| fits | `c666da0  made for`, EXIT:0 | `package-fits.log` |

Red first: hosted run **51428388863** (dispatch on
`test/github-actions-crashutilities` @ `ccbfc85`) ladder failure - unit
EXIT:101, three errors `E0425` for the missing `spawned_message` /
`spawn_destination` (62 baseline intact), e2e skipped by `needs: ladder`.
Attempt **51430519161**: fmt EXIT:1 - rustfmt `array_width` (60) wanted the
`spawn_destination` array vertical; fixed exactly that layout. Product-green
attempt **51432020578**: ladder green, default PASS + EXIT:0, but the SELFTEST
leg still failed at the i-open leg: the spawn leg's y tolerance (+-1) let the
inverted expectation 71 pass on the observed 70.0. Harness-only fix
(tolerance +-0.5, assertion text unchanged), then the final green run.

Final run **51436155216** (test-branch push trigger at head `28471472`,
ubuntu-24.04): fmt EXIT:0; unit 64 passed, 0 failed; clippy EXIT:0, 0
warnings; package build x2 byte-identical; `check` EXIT:0; `fits` EXIT:0;
e2e default **PASS + EXIT:0**; inverted SELFTEST **FAIL + EXIT:1**.

Package: **0.2.14, 58,303 B, sha256
`d6c1b6c864d7e6b267842530038169d462901422ac9ad089dc0ad347a1e09112`** (after:
0.2.13 was 57,907 B `38e9c9bd...81af3`), two builds identical, deployed to the
port root by `gh-slice.sh mirror` (`package-deployed.txt`). `runtime.rs`
sha256 `f8b83df5a5ccc0c0afc40d34730f0cf51626a24a9f15604a24d9abee80561f8a`;
`lib.rs` `326ab22042b38996e676c6a37a1f47e8d6dd3113f498ad7b66391e5f2403ea17`;
`tools/e2e.sh` `4934ccac9ee6fde8ccde81a93b9c74909d8011a0cb61868445e80c82e1f37177`.

### In-game proof (run 51436155216, exact lines)

- Named form: `spawn unstuck: Player79965 at 20.5 70.0 20.5 in
  minecraft:overworld` after `setworldspawn 20 70 20` (run from the
  Overworld) and burying the player in the End at `10.5 70 10.5`; the reply
  `Sent Player Player79965 to Spawn` was asserted exact first. The old
  substitute would have answered the End column top instead.
- Self form: `position after unstuck: 20.5 70.0 20.5 in
  minecraft:overworld`.
- Named form again: `named unstuck: Player79965 at 20.5 70.0 20.5 in
  minecraft:overworld`.
- **SELFTEST=1** inverts the expected y to 71: `FAIL: spawn unstuck left the
  player at 20.5 70.0 20.5 instead of 20 71 20 (selftest, must fail)` +
  EXIT:1.
- All pre-existing legs green in the same run (PASS line): callitemclear
  countdown, entity legs, chunks substitute/faithful/byticket/dim/all-levels,
  blockentity census/find/delete + dim scope, `i read`/`i remove`, `i open`/
  `i enderchest`, tp refusal/Nether, named tp forms and refusals;
  CONTROL_GAME silent for the named forms.

Visual: screenshots read-open 1 frame(s), sha256 3341b54c234d7d156a169d42cfcfe21d1ed3683729afd8a50d50f526999d4d06, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full runner_label=ubuntu-24.04 from the dispatch probe; admission refused that dispatch on the GitHub queue backlog at cap, so the test-branch push trigger ran 51436155216 on ubuntu-24.04); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51436155216`) showed
the chest menu titled `Player79965's Inventory` with the diamond stack x3 in
the first top slot, the caller's inventory below and the `Offhand`/`Armor`/
`Inventory` read headers with `[0] minecraft:diamond` in chat, matching the
parsed slot-300 x3 assertion; PNG deleted locally after the verdict
(`evidence/crashutilities/shots-51436155216/` keeps the manifest and the
verdict).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| `unstuck` self + named to the world spawn | `tested` (hosted run 51436155216, exact lines; SELFTEST y inversion EXIT:1) |
| safe-spot fallback (spawn read `None`) | unit-tested only (`spawn_destination`/`spawned_message` rules; not reachable in game on a server) |
| refused spawn teleport line | not exercised in game (every spawn landing was accepted) |
| every pre-existing family | `tested` in the same hosted run 51436155216 |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

### Changelog 0.2.14

`/cu unstuck` and `/cu unstuck <name>` now send you (or that online player)
to the world spawn and say so with the upstream line "Sent Player <name> to
Spawn", instead of lifting you to the top of your column. The safe-spot rule
remains only for a world whose spawn cannot be read. All previous commands
unchanged and re-proven in game on the new bytes via the hosted pipeline.

## Next slice

Re-check `blocked(census-propagation-drift)` at c666da0 with one bylocation-vs-counts probe run (composition in the chunkcounts gate log - do not redo it if the numbers still drift): capture the bylocation ENTITY_TICKING/FULL censuses and a plain-counts probe in the same run and compare; at c666da0 the block was re-affirmed by source grep only (`ticket_levels.rs:689 fn rebuild`, `:673`/`:694 propagate`), not by a fresh measurement. If the census composition is exact at this pin, land plain `cu chunks` counts behind the same-run equality assert (the reverted patch is described in the chunkcounts gate log); if it still drifts, record the measured delta and keep the block. In game: `ctl chat "/cu chunks"` must print `ENTITY_TICKING: <n>` equal to the bylocation ENTITY_TICKING census from the same run and `FULL: <n>` equal to its census, with `SELFTEST=1` inverting one expected count to FAIL `EXIT:1` naming the observed line. Why it fits: server-only/logic tier, same command family, and it closes the last chunks sub-form. `memoryCheck` stays `blocked(no-heap-sampling-api)`, `e remove regex` stays `blocked(regex-crate)`, `cu activity` stays `blocked(no-playerdata-listing)` and offline reads `blocked(offline-playerdata-load)` until their surfaces appear. GH-first (`gh-slice.sh` on `test/github-actions-crashutilities`).

## ee172b7 re-cut + census-propagation-drift probe (0.2.15, 2026-12-24, GH-primary)

Gate log: `ports/_shared/evidence/crashutilities-topup27/gate.log`. Campaign pin re-cut to Horizon
`ee172b7b26ebc080a62d0914363e5e3c4de68c84` + horizon-mixins `4b21053b491513f3991272cca1898e39889de06c`,
launcher 0.2.123, game 26.4.1. `repin-port.sh crashutilities --check` exit 0, then `--bump patch --apply`
moved `[native] game` 26.3 -> 26.4.1 and `horizon` c666da0 -> ee172b7, staged `.horizon/sdk/` from
`ports/_shared/sdk/ee172b7/` and bumped `horizon-mod.toml` + `Cargo.toml` to **0.2.15**. Gates:
`licence-gate.py crashutilities` exit 0 (MIT, dispatchable); `dispatch-gate.py crashutilities` exit 0
(OURS on main -> Update); registry main head 0.2.14 (`d6c1b6c864d7e6b267842530038169d462901422ac9ad089dc0ad347a1e09112`, ours), no open PR, so 0.2.15 is unused.

### blocked(census-propagation-drift) re-check at ee172b7 — measured, block kept

Fresh same-run probe (`cu chunks bylocation ENTITY_TICKING` / `FULL` censuses vs plain `cu chunks`
counts), hosted probe run **51614594829** on `test/github-actions-crashutilities` @ `a0b38c8c`, ladder
green (fmt EXIT:0; unit **65 passed**, 0 failed = 64 baseline + `chunks_plain_counts_compose_exact`;
clippy EXIT:0, 0 warnings; package x2 byte-identical 59,538 B sha256
`f5d9e43cec059b1be4c535caeea8072be325b582f5bf6ba1b3878b93fcadfc05`; check EXIT:0, fits EXIT:0),
e2e **FAIL at the same-run equality assert (EXIT:1)**:

- bylocation censuses (same run, stationary player in the End): ENTITY_TICKING **227**, FULL **0**.
- plain `cu chunks` reply: BLOCK_TICKING **64**, ENTITY_TICKING **225** (tickets dragon 1, forced 1,
  player 1), FULL group absent (zero chunks); total 289 loaded.
- exact log line: `FAIL: counts ENTITY_TICKING: expected 227, observed '225' (bylocation census 227)`
  (`ports/_shared/evidence/crashutilities-topup27/probe-51614594829/e2e-transcript.log`).
- **DELTA = 2 ENTITY_TICKING chunks** (225 vs 227; the reads are ~60 ticks apart and the pin rebuilds
  and propagates its ticket snapshot per update: `crates/horizon-client/src/ticket_levels.rs:896 fn
  rebuild(..)`, `:856`/`:903 self.fields.propagate()`, call sites from `:789 update`). Same delta as
  c666da0 (225 vs 227); 7ec3f5b measured 625 vs 690 (delta 65). Cross-command census equality is not
  exact at ee172b7, so **`blocked(census-propagation-drift)` stands**; plain counts product code and
  the probe e2e leg were reverted before the final build.

TDD red first: hosted run **51606531407** (unit EXIT:101, six missing-symbol errors: `NON_TICKING_NOTE`,
`Action::ChunksCounts` x2, `chunk_counts_reply` x3; e2e skipped by needs: ladder). Attempts kept:
51608662062 fmt EXIT:1 (two layout diffs only, fixed); 51610718545 ladder green but e2e red before the
probe at the pre-existing blockentity furnace find capture — harness hardened only (`be_say_until`
bounded re-issue of the read-only blockentity commands; assertions unchanged).

### Final green run on the 0.2.15 recut bytes (run 51616923323)

`ROUTE_DECISION backend=github kind=full run=51616923323 runner_label=ubuntu-24.04`; head `96ea4ee3`.
Ladder SUCCESS: fmt EXIT:0; unit **64 passed**, 0 failed; clippy EXIT:0, 0 warnings; package build x2
byte-identical (`BUILD_CMP=identical`); `check` EXIT:0:
`crashutilities 0.2.15 (native-mod, format native-1/ee172b7b26ebc080a62d0914363e5e3c4de68c84/4b21053b491513f3991272cca1898e39889de06c, for 26.4.1)`;
`fits` EXIT:0 `ee172b7  made for`. e2e SUCCESS: default **PASS + EXIT:0**, inverted SELFTEST
**FAIL + EXIT:1** (`FAIL: spawn unstuck left the player at 20.5 70.0 20.5 instead of 20 71 20
(selftest, must fail)`); `SHOT_GATE=PASS run=51616923323 mod=crashutilities frames=1`.

Package: **0.2.15, 58,370 B, sha256
`d3431c57d9658802519157a8ef36921ba701c256300844067f7b90a36fb8ec0b`** (after: 0.2.14 was 58,303 B
`d6c1b6c864d7e6b267842530038169d462901422ac9ad089dc0ad347a1e09112`), two builds identical, deployed to the port root by
`gh-slice.sh mirror`. `src/runtime.rs` sha256
`f8b83df5a5ccc0c0afc40d34730f0cf51626a24a9f15604a24d9abee80561f8a` and `src/lib.rs`
`326ab22042b38996e676c6a37a1f47e8d6dd3113f498ad7b66391e5f2403ea17` are byte-identical to 0.2.14 (probe
reverted); `tools/e2e.sh`
`758e0f26d06b8ecb52619b2ba2e201b2b2540d4af2cbfddaa851f64b8ed175d2` (harness-only: default CTL/RES
re-pointed to horizon-ee172b7/26.4.1 + bounded blockentity capture; not packed); `horizon-mod.toml`/
`Cargo.toml` 0.2.15 @ ee172b7/4b21053b/game 26.4.1.

In-game proof (run 51616923323 exact lines): `i open lists diamond at menu slot 300 x3 (pre-open pin
slot 0)`; `i open edit parsed back exact after close (pin slot 0 -> 1)`; `spawn unstuck: Player20393 at
20.5 70.0 20.5 in minecraft:overworld`; `position after unstuck: 20.5 70.0 20.5 in
minecraft:overworld`; `named unstuck: Player20393 at 20.5 70.0 20.5 in minecraft:overworld`; `i read
sections exact (diamond slot 0)`; `diamond gone from i read after remove`; `control inventory: no i
read reply without the package`; all pre-existing legs in the PASS line.

Visual: screenshots read-open 1 frame(s), sha256 136b01bacb55230964f7a92f8d5fd578bec3a4959aed8ca271ef441e789ab2bc, verdict recorded, PNGs deleted
CI: backend=github (ROUTE_DECISION backend=github kind=full run=51616923323 runner_label=ubuntu-24.04); single backend: no other backend tried

The frame (`crashutilities-iopen-menu.png` from `e2e-shots-51616923323`) showed the chest menu titled
`Player20393's Inventory` with the diamond stack x3 in the first top slot, the caller's inventory
below, and the earlier `i read` headers Offhand/Armor/Inventory with `[0] minecraft:diamond` in chat
behind it — matching the parsed slot-300 x3 assertion and post-edit `[1] minecraft:diamond`; the PNG
was deleted locally after the verdict (`evidence/crashutilities/shots-51616923323/` keeps the
manifest and verdict).

### Coverage rows for this slice

| Family | Verdict |
|---|---|
| plain `cu chunks` counts | `blocked(census-propagation-drift)` — measured at ee172b7: ENTITY_TICKING census 227 vs counts 225 (delta 2), FULL 0 vs absent; probe reverted (run 51614594829) |
| `cu activity` | `blocked(no-playerdata-listing)` (host grep at ee172b7: no saved-player enumeration) |
| offline `i read` / `i open` / `i enderchest` | `blocked(offline-playerdata-load)` (`native_profiles.rs:49,61` still dedicated-server-only) |
| `memoryCheck` | `blocked(no-heap-sampling-api)` (no heap/memory-sampling surface at ee172b7) |
| `e remove regex` | `blocked(regex-crate)` (only dependency horizon-mod-api) |
| every landed command family | `tested` in the same hosted run 51616923323 (default PASS + inverted SELFTEST; 1 frame read-open) |

Skills: superpowers/using-superpowers,writing-plans,test-driven-development,systematic-debugging,verification-before-completion; BeautifulRust/rust-best-practices

## Next slice

Re-gate the pin-gated blocks in one sweep at the next pin before any other work: `blocked(census-propagation-drift)` (plain `cu chunks` counts: only a pin guaranteeing a consistent ticket snapshot reopens it; one bylocation-vs-counts run, do not redo the composition if the numbers still drift; at ee172b7 delta 2), `blocked(no-playerdata-listing)` (`cu activity`), `blocked(offline-playerdata-load)` (offline `i read`), `blocked(no-heap-sampling-api)` (`memoryCheck`), `blocked(regex-crate)`. If a saved-player enumeration surface appears, land `cu activity`: in game stage a second saved player's `<world>/players/data/<uuid>.dat` + usercache entry in the scratch home, run `ctl chat "/cu activity"` and assert the parsed Day listing names that player (the Day count equals the staged-file count), with `SELFTEST=1` inverting the expected Day count to FAIL `EXIT:1` naming the observed listing. If `profile_by_name` resolves integrated-server names, land offline `i read`: `ctl chat "/cu i read <name>"` must print the Offhand/Armor/Inventory headers and the staged `[0] minecraft:diamond`, with SELFTEST inverting the listed slot count. If a heap surface appears, `ctl chat "/cu memoryCheck"` must print the parsed heap line and SELFTEST invert the expected used bytes. Why it fits: server-only/logic tier, every other upstream family carries a landed or precisely blocked verdict; GH-first (`gh-slice.sh` on `test/github-actions-crashutilities`).
