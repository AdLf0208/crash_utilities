//! Crash Utilities for Horizon: server-admin commands from Crash Utilities 9.0.4.
//!
//! Every rule (the command grammar, the item-clear schedule, the config, every
//! message) is in [`runtime`], which the port's own tests exercise with no game.
//! This file is the glue: where the game's moments meet those rules.
//!
//! The 0.1.0 bundle answered a raw command line from `perform_command`. That hook
//! is retired: a command now reaches a mod through the server's own dispatcher
//! (`run_mod_command`), so [`usages`] registers the tree, the dispatcher parses
//! the line, and [`command_line`] renders the parsed invocation back into the
//! canonical line [`runtime::parse`] owns. The one visible difference is that the
//! dispatcher's literals are lowercase, so `callItemClear` and `entityData` are
//! spelled `callitemclear` and `entitydata` at the prompt (see `notes.md`).
//!
//! The countdown and the queued self-teleports run at the end of a running
//! server tick, where the host's writes are allowed. `Config` is the one place
//! a mod's own settings live now (`register_configs` writes the default file,
//! `config_loading` hands the text over, `config_reloading` re-reads it), so the
//! config file keeps its 0.1.0 name and path, `config/crashutilities.toml`.
pub mod nbt_text;
pub mod runtime;

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use mod_api::{
    self, BlockShapeKind, ChunkLoadEvent, ChunkUnloadEvent, Command, CommandArgumentValue,
    CommandInvocation, CommandSource, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent,
    EntityRef, EntityTickListenedEvent, EntityTickPreEvent, Flow, Hooks, HostSide, MobCategory,
    PlayerRef, RegisterCommandsEvent, RegisterConfigsEvent, RunModCommandEvent,
    ServerAboutToStartEvent, ServerHost, ServerTickEvent, ServerTickPhase, Tag, Text,
};

use crate::runtime::{
    Action, CHUNK_LIST_LIMIT, ChunkTable, ClearSchedule, ColumnBlock, Config, DIMENSIONS, HELP,
    ROOTS, already_scheduled_message, chunk_of_block, chunks_reply, chunks_with_location,
    chunks_with_ticket, clear_schedule, cleared_message, count_message, dimension_bounds,
    disabled_message, entity_data_message, entity_found_message, kind_matches, level_sections,
    location_reply, no_entities_message, no_safe_spot_message, parse, parse_config, period_ticks,
    prevented_message, removed_message, safe_spot, short, teleport_failed_message,
    teleported_message, teleporting_message, ticket_reply, ticket_word, title_command, to_toml,
    unknown_dimension_message, unsticking_message, unstuck_message, warning_message,
};

/// The mod's id: the config's owner, and the manifest's identity.
const MOD_ID: &str = "crashutilities";

/// The config file's name in the game's `config/` folder: the 0.1.0 path.
const CONFIG_FILE: &str = "crashutilities.toml";

/// The box the item count uses: the whole level (the world border is ±30M).
const ITEM_BOX: f64 = 30_000_000.0;

/// The longest NBT line `/cu e entityData` prints, in characters.
const NBT_LINE: usize = 300;

/// The answer to a self-teleport asked from the console or a command block. The
/// 0.1.0 hook only heard a player's own line; the dispatcher also reaches a
/// console, which has nobody to move.
const PLAYER_ONLY: &str = "Run this command as a player: it moves the one who typed it";

/// One scheduled item clear. The countdown is advanced at the server tick's end.
struct Countdown {
    dimension: String,
    schedule: ClearSchedule,
    elapsed: u64,
    fired: usize,
    title_pending: bool,
    title_text: String,
    warning_text: String,
    maximum: usize,
}

/// A self-teleport queued by a command, run at the server tick's end.
enum Pending {
    Teleport {
        player: PlayerRef,
        name: String,
        dimension: &'static str,
        pos: [i32; 3],
    },
    Unstuck {
        player: PlayerRef,
        name: String,
    },
    /// `/cu chunks bylocation` is answered at the next server tick, like
    /// `unstuck`: the caller's position read inside `run_mod_command` does
    /// not reflect where the player actually is (measured in game: the
    /// travel leg listed chunk `0, 0` first from 100 chunks away).
    ChunksByLocation {
        player: PlayerRef,
        dimension: String,
        /// `None` is the tracked substitute (nearest-first); `Some(loc)` is
        /// upstream's status-word filter over live chunks.
        loc: Option<String>,
        /// `Some(tic)` is upstream's ticket-name filter (`ChunksByTicket`);
        /// mutually exclusive with `loc`.
        tic: Option<String>,
        /// `true`: `dimension` names the target level (live reads resolve it
        /// by name instead of via the caller); `false`: caller's level.
        scoped: bool,
        /// `true`: answer per level for every dimension, sectioned.
        all_levels: bool,
    },
}

/// The port's own state for one open world.
#[derive(Default)]
struct State {
    config: Config,
    pending: Vec<Pending>,
    countdown: Option<Countdown>,
    ticks: u64,
    next_periodic: u64,
}

/// The port.
///
/// `Hooks` is `Any + Send + Sync`, and the macro boxes one `Default` instance for
/// the session, so the state lives on it behind a `Mutex` and dies with the game.
#[derive(Default)]
struct Mod {
    state: Mutex<Option<State>>,
    /// The entities seen ticking, by id: `(dimension, kind)`.
    ///
    /// `entity_tick_pre` is the one enumeration of mobs, item entities, minecarts
    /// and boats the port needs for `/cu e remove|entityData|find`; the entries
    /// are pruned when a command finds the entity gone. A `BTreeMap` keeps the
    /// readouts in id order.
    tracked: Mutex<BTreeMap<u32, (String, String)>>,
    /// The chunks seen loaded, per dimension, for `/cu chunks bylocation`.
    /// Pruned on `chunk_unload` and reset with the world, like `tracked` —
    /// except at `server_started`, before which the spawn chunks already load.
    chunks: Mutex<ChunkTable>,
}

impl Mod {
    fn state(&self) -> MutexGuard<'_, Option<State>> {
        self.state
            .lock()
            .expect("the crashutilities state lock is held for one short step")
    }

    fn tracked(&self) -> MutexGuard<'_, BTreeMap<u32, (String, String)>> {
        self.tracked
            .lock()
            .expect("the crashutilities entity table is held for one short step")
    }

    fn chunks(&self) -> MutexGuard<'_, ChunkTable> {
        self.chunks
            .lock()
            .expect("the crashutilities chunk table is held for one short step")
    }

    /// Take a config the game read (or re-read) for this mod.
    fn apply_config(&self, mod_id: &str, text: &str, reschedule: bool) {
        if mod_id != MOD_ID {
            return;
        }
        // Parse warnings are dropped: a native mod may not add a crate, the SDK
        // exports no logger, and the file's own comments carry the defaults.
        let (config, _warnings) = parse_config(text);
        let mut guard = self.state();
        let state = guard.get_or_insert_with(State::default);
        state.config = config;
        if reschedule {
            // Upstream restarts its task on a config reload; the next check is a
            // full period out, from now.
            state.next_periodic = state.ticks + period_ticks(state.config.timer_minutes);
        }
    }

    /// `/cu callItemClear`: count now, and start the configured countdown when the
    /// level is at or above the limit (upstream `ItemClearCommand.java:25-32`,
    /// `ClearItemTask.java:57-116`).
    fn start_manual_clear(&self, host: &mut dyn ServerHost, dimension: &str) {
        let config = {
            let guard = self.state();
            guard
                .as_ref()
                .map_or_else(Config::default, |state| state.config.clone())
        };
        if !config.enabled {
            feedback(host, disabled_message());
            return;
        }
        let count = count_items(host, dimension);
        feedback(host, &count_message(count, config.maximum));
        if count < config.maximum {
            return;
        }
        let Some(schedule) = clear_schedule(&config.warnings) else {
            return;
        };
        let mut guard = self.state();
        let Some(state) = guard.as_mut() else {
            return;
        };
        if state.countdown.is_some() {
            drop(guard);
            feedback(host, already_scheduled_message());
            return;
        }
        state.countdown = Some(Countdown {
            dimension: dimension.to_owned(),
            schedule,
            elapsed: 0,
            fired: 0,
            title_pending: config.title,
            title_text: config.title_text,
            warning_text: config.warning_text,
            maximum: config.maximum,
        });
    }

    /// Queue a self-teleport and answer with the line upstream prints when the
    /// command is taken.
    fn queue_teleport(
        &self,
        host: &mut dyn ServerHost,
        caller: Option<PlayerRef>,
        dimension: &'static str,
        pos: [i32; 3],
    ) {
        let Some(player) = caller else {
            feedback(host, PLAYER_ONLY);
            return;
        };
        let name = player.name(host).unwrap_or_default();
        feedback(host, &teleporting_message(&name, dimension, pos));
        let mut guard = self.state();
        if let Some(state) = guard.as_mut() {
            state.pending.push(Pending::Teleport {
                player,
                name,
                dimension,
                pos,
            });
        }
    }

    /// The background check (`ClearItemTask.java:43-60`): count the level in place
    /// and start a countdown when it reached the limit.
    fn periodic_check(&self, host: &mut dyn ServerHost) {
        let (due, config) = {
            let guard = self.state();
            let Some(state) = guard.as_ref() else {
                return;
            };
            (
                state.config.enabled
                    && state.countdown.is_none()
                    && state.ticks >= state.next_periodic,
                state.config.clone(),
            )
        };
        if !due {
            return;
        }
        let dimension = host.dimension().to_owned();
        let count = count_items(host, &dimension);
        let Some(schedule) = clear_schedule(&config.warnings) else {
            return;
        };
        let mut guard = self.state();
        let Some(state) = guard.as_mut() else {
            return;
        };
        state.next_periodic = state.ticks + period_ticks(state.config.timer_minutes);
        if count < config.maximum || state.countdown.is_some() {
            return;
        }
        state.countdown = Some(Countdown {
            dimension,
            schedule,
            elapsed: 0,
            fired: 0,
            title_pending: config.title,
            title_text: config.title_text,
            warning_text: config.warning_text,
            maximum: config.maximum,
        });
    }

    /// One command line, parsed by [`runtime::parse`], run against the caller.
    fn run_action(
        &self,
        host: &mut dyn ServerHost,
        caller: Option<PlayerRef>,
        dimension: &str,
        action: Action<'_>,
    ) {
        match action {
            Action::Help => {
                for line in HELP {
                    feedback(host, line);
                }
            }
            Action::RemoveItems => {
                let removed = clear_items(host, dimension);
                feedback(host, &removed_message(removed));
            }
            Action::RemoveEntities { filter } => {
                let removed = remove_entities(host, &self.tracked, dimension, filter);
                feedback(host, &removed_message(removed));
            }
            Action::EntityData { filter } => {
                let printed = entity_data(host, &mut self.tracked(), dimension, filter);
                if printed == 0 {
                    feedback(host, &no_entities_message(filter));
                }
            }
            Action::FindEntities { needle } => {
                let found = find_entities(host, &mut self.tracked(), dimension, needle);
                if found == 0 {
                    feedback(host, &no_entities_message(needle));
                }
            }
            Action::ChunksByLocation => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                // Answered at the next server tick (see `Pending`): queue it.
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: dimension.to_owned(),
                        loc: None,
                        tic: None,
                        scoped: false,
                        all_levels: false,
                    });
                }
            }
            Action::ChunksByLocationWord { loc } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: dimension.to_owned(),
                        loc: Some(loc.to_owned()),
                        tic: None,
                        scoped: false,
                        all_levels: false,
                    });
                }
            }
            Action::ChunksByTicket { tic } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: dimension.to_owned(),
                        loc: None,
                        tic: Some(tic.to_owned()),
                        scoped: false,
                        all_levels: false,
                    });
                }
            }
            Action::ChunksByLocationIn { dimension: target } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: target.to_owned(),
                        loc: None,
                        tic: None,
                        scoped: true,
                        all_levels: false,
                    });
                }
            }
            Action::ChunksByLocationWordIn {
                dimension: target,
                loc,
            } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: target.to_owned(),
                        loc: Some(loc.to_owned()),
                        tic: None,
                        scoped: true,
                        all_levels: false,
                    });
                }
            }
            Action::ChunksByTicketIn {
                dimension: target,
                tic,
            } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: target.to_owned(),
                        loc: None,
                        tic: Some(tic.to_owned()),
                        scoped: true,
                        all_levels: false,
                    });
                }
            }
            Action::ChunksByLocationAll => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: dimension.to_owned(),
                        loc: None,
                        tic: None,
                        scoped: false,
                        all_levels: true,
                    });
                }
            }
            Action::ChunksByLocationWordAll { loc } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: dimension.to_owned(),
                        loc: Some(loc.to_owned()),
                        tic: None,
                        scoped: false,
                        all_levels: true,
                    });
                }
            }
            Action::ChunksByTicketAll { tic } => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::ChunksByLocation {
                        player,
                        dimension: dimension.to_owned(),
                        loc: None,
                        tic: Some(tic.to_owned()),
                        scoped: false,
                        all_levels: true,
                    });
                }
            }
            Action::CallItemClear => self.start_manual_clear(host, dimension),
            Action::Teleport { dimension, pos } => {
                self.queue_teleport(host, caller, dimension, pos);
            }
            Action::Unstuck => {
                let Some(player) = caller else {
                    feedback(host, PLAYER_ONLY);
                    return;
                };
                let name = player.name(host).unwrap_or_default();
                feedback(host, &unsticking_message(&name));
                let mut guard = self.state();
                if let Some(state) = guard.as_mut() {
                    state.pending.push(Pending::Unstuck { player, name });
                }
            }
            Action::BadDimension(word) => feedback(host, &unknown_dimension_message(word)),
            Action::Usage(line) => feedback(host, line),
            Action::Unknown => {}
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare `config/crashutilities.toml`; the game writes `default` there when
    /// the file is missing (`config_loading` then hands it back).
    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        let default = to_toml(&Config::default());
        event
            .configs
            .push(mod_api::Config::new(MOD_ID, ConfigKind::Server, &default).file(CONFIG_FILE));
    }

    /// The config was read: ours is the only one this mod parses. Every mod hears
    /// every config, so the id is checked.
    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        self.apply_config(&event.config.mod_id, &event.config.text, false);
    }

    /// The config file changed on disk: re-read it and restart the period, as
    /// upstream restarts its task on a config reload.
    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        self.apply_config(&event.config.mod_id, &event.config.text, true);
    }

    /// Before the worlds open: a new world starts with no countdown, no pending
    /// teleport and a full period before its first background check.
    fn server_about_to_start(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut ServerAboutToStartEvent,
    ) {
        let mut guard = self.state();
        let state = guard.get_or_insert_with(State::default);
        state.pending.clear();
        state.countdown = None;
        state.ticks = 0;
        state.next_periodic = period_ticks(state.config.timer_minutes);
        // No chunk of the world being opened can be tracked yet.
        self.chunks().reset_all();
    }

    /// The `/cu` usages, at permission level 2 (upstream's `CommandUtils.java:21`).
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in usages() {
            event.commands.push(Command::op(&usage, 2));
        }
    }

    /// A line the dispatcher parsed and allowed: claim it when it is ours.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let line = command_line(event.command);
        let action = parse(&line);
        if matches!(action, Action::Unknown) {
            return Flow::Continue;
        }
        let caller = match event.source {
            CommandSource::Player { player, .. } => Some(*player),
            _ => None,
        };
        // `execute in` moves the execution level; a plain command runs in the
        // level the caller is in, which is what 0.1.0 read.
        let dimension = event
            .command
            .dimension
            .id(host)
            .unwrap_or_else(|| host.dimension().to_owned());
        self.run_action(host, caller, &dimension, action);
        Flow::Cancel
    }

    /// The end of a running server tick: run the queued teleports, advance the
    /// item-clear countdown, then run the background check.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        let world_running = match event.phase {
            ServerTickPhase::ServerTickEnd { world_running } => world_running,
            _ => return,
        };
        if !world_running {
            return;
        }
        let (pending, countdown) = {
            let mut guard = self.state();
            let Some(state) = guard.as_mut() else {
                return;
            };
            state.ticks += 1;
            (std::mem::take(&mut state.pending), state.countdown.take())
        };
        for item in pending {
            run_pending(host, item, &self.chunks);
        }
        if let Some(countdown) = countdown {
            let next = advance_countdown(host, countdown);
            let mut guard = self.state();
            if let Some(state) = guard.as_mut() {
                state.countdown = next;
            }
        }
        self.periodic_check(host);
    }

    /// An entity about to tick: remember it, so `/cu e` has something to walk. The
    /// tick is never cancelled, and the table is only written when something
    /// changed, so this stays cheap for a world full of entities.
    fn entity_tick_pre(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityTickPreEvent<'_>,
    ) -> Flow {
        let mut tracked = self.tracked();
        match tracked.get_mut(&event.entity) {
            Some((dimension, kind)) => {
                if dimension != event.dimension {
                    dimension.clear();
                    dimension.push_str(event.dimension);
                }
                if kind != event.kind {
                    kind.clear();
                    kind.push_str(event.kind);
                }
            }
            None => {
                tracked.insert(
                    event.entity,
                    (event.dimension.to_owned(), event.kind.to_owned()),
                );
            }
        }
        Flow::Continue
    }

    /// An entity left a level (picked up, merged, despawned, burnt, blown up, killed, taken by a
    /// hopper, a portal, or its chunk unloaded): forget it, so the table stays bounded by the
    /// entities that are actually live and a long uptime's churn cannot grow it.
    fn entity_leave_level(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::EntityLeaveLevelEvent<'_>,
    ) {
        forget(&mut self.tracked(), event.entity);
    }

    /// A chunk came into the world: remember it for `/cu chunks bylocation`.
    /// The chunks around the spawn arrive before `server_started`, so they are
    /// tracked here and never reset away there.
    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        self.chunks().mark_loaded(event.dimension, event.chunk);
    }

    /// A chunk left the world: forget it, so the table stays bounded by the
    /// chunks that are actually loaded.
    fn chunk_unload(&self, _host: &mut dyn ServerHost, event: &mut ChunkUnloadEvent<'_>) {
        self.chunks().mark_unloaded(event.dimension, event.chunk);
    }

    /// A level unloaded: every entity the table holds in that dimension is gone with it.
    fn level_unload(&self, _host: &mut dyn ServerHost, event: &mut mod_api::LevelUnloadEvent<'_>) {
        forget_dimension(&mut self.tracked(), event.dimension);
        self.chunks().forget_dimension(event.dimension);
    }

    /// A world opened or closed: the world's entities leave with it (a world close is not told to
    /// every entity), so the table is reset here as well as on each entity's own leave.
    fn world_lifecycle(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::WorldLifecycleEvent<'_>,
    ) {
        if matches!(
            event.phase,
            mod_api::WorldPhase::WorldOpenFailed
                | mod_api::WorldPhase::WorldCloseFinal
                | mod_api::WorldPhase::WorldCloseFailed
        ) {
            forget_world(&mut self.tracked());
            self.chunks().reset_all();
        }
    }

    /// A server starts: nothing from an earlier world may be walked by `/cu e`.
    fn server_started(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStartedEvent) {
        forget_world(&mut self.tracked());
    }

    /// The game tells entity ticks only while a mod listens; this mod does, or
    /// `entity_tick_pre` never fires and `/cu e` sees nothing.
    fn entity_tick_listened(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityTickListenedEvent,
    ) {
        event.listened = true;
    }
}

/// Remove one entity from the tracked table, if it is there.
fn forget(tracked: &mut BTreeMap<u32, (String, String)>, id: u32) {
    tracked.remove(&id);
}

/// Remove every entity the table holds in `dimension`.
fn forget_dimension(tracked: &mut BTreeMap<u32, (String, String)>, dimension: &str) {
    tracked.retain(|_, (known, _)| known != dimension);
}

/// Reset the table when a world or server starts or closes.
fn forget_world(tracked: &mut BTreeMap<u32, (String, String)>) {
    tracked.clear();
}

/// Every usage the tree declares: both upstream roots, the three entity aliases,
/// and the spellings the dispatcher's lowercase literals allow.
fn usages() -> Vec<String> {
    let mut usages = Vec::new();
    for root in ROOTS {
        for entities in ["e", "entities", "entity"] {
            // One usage only: a literal `remove items` beside the `<type>` argument makes the
            // dispatcher's merged tree shadow the argument node, so `/cu e remove sheep` was
            // accepted and silently dropped. `items` is a value of the same argument, and
            // `runtime::parse` maps it to `RemoveItems`.
            usages.push(format!("{root} {entities} remove <type:word>"));
            usages.push(format!("{root} {entities} entitydata <type:word>"));
            usages.push(format!("{root} {entities} find <name:word>"));
        }
        usages.push(format!("{root} help"));
        usages.push(format!("{root} chunks bylocation"));
        usages.push(format!("{root} chunks bylocation <loc:word>"));
        usages.push(format!("{root} chunks byticket <tic:word>"));
        usages.push(format!("{root} chunks all bylocation"));
        usages.push(format!("{root} chunks all bylocation <loc:word>"));
        usages.push(format!("{root} chunks all byticket <tic:word>"));
        usages.push(format!("{root} chunks <dimension:word> bylocation"));
        usages.push(format!(
            "{root} chunks <dimension:word> bylocation <loc:word>"
        ));
        usages.push(format!(
            "{root} chunks <dimension:word> byticket <tic:word>"
        ));
        usages.push(format!("{root} callitemclear"));
        usages.push(format!(
            "{root} tp <dimension:word> <x:integer> <y:integer> <z:integer>"
        ));
        usages.push(format!("{root} unstuck"));
    }
    usages
}

/// The canonical line for a parsed invocation, so [`runtime::parse`] stays the
/// port's only parser (`Action` carries borrowed words, so the line is built
/// first and parsed from it).
fn command_line(invocation: &CommandInvocation) -> String {
    // The dispatcher hands literals and arguments separately, so an
    // interleaved argument (`chunks <dimension> bylocation`) would render
    // after every literal and misparse (measured in game: the scoped forms
    // fell through to Usage). Re-insert a `dimension` argument right after
    // the `chunks` literal; every other argument keeps its trailing place.
    let mut parts: Vec<String> = invocation.literals.clone();
    let mut trailing: Vec<String> = Vec::new();
    for argument in &invocation.arguments {
        let rendered = match &argument.value {
            CommandArgumentValue::String(text) => text.clone(),
            CommandArgumentValue::Integer(value) => value.to_string(),
            // The tree declares no other kind.
            _ => continue,
        };
        if argument.name == "dimension"
            && let Some(pos) = parts.iter().position(|literal| literal == "chunks")
        {
            parts.insert(pos + 1, rendered);
            continue;
        }
        trailing.push(rendered);
    }
    parts.extend(trailing);
    parts.join(" ")
}

/// Advance one countdown by a tick; `Some` puts it back when it has not finished.
fn advance_countdown(host: &mut dyn ServerHost, mut countdown: Countdown) -> Option<Countdown> {
    countdown.elapsed += 1;
    if countdown.title_pending {
        countdown.title_pending = false;
        let _ = host
            .commands()
            .run_command(&title_command(&countdown.title_text));
    }
    while countdown.fired < countdown.schedule.warnings.len() {
        let warning = countdown.schedule.warnings[countdown.fired];
        if countdown.elapsed < warning.due_tick {
            break;
        }
        let line = warning_message(&countdown.warning_text, warning.seconds);
        let _ = host.messages().broadcast(Text::literal(line));
        countdown.fired += 1;
    }
    if countdown.elapsed >= countdown.schedule.total_ticks {
        let count = count_items(host, &countdown.dimension);
        if count > countdown.maximum {
            clear_items(host, &countdown.dimension);
            let line = cleared_message(count);
            let _ = host.messages().broadcast(Text::literal(line));
        } else {
            let line = prevented_message(count);
            let _ = host.messages().broadcast(Text::literal(line));
        }
        return None;
    }
    Some(countdown)
}

/// The upstream status word for one chunk's full status, or `None` when the
/// read fails or a future variant has no upstream word yet.
fn status_word(chunk: &mod_api::ChunkRef, host: &mut dyn ServerHost) -> Option<&'static str> {
    Some(match chunk.full_status(host)? {
        mod_api::FullChunkStatus::Full => "FULL",
        mod_api::FullChunkStatus::BlockTicking => "BLOCK_TICKING",
        mod_api::FullChunkStatus::EntityTicking => "ENTITY_TICKING",
        mod_api::FullChunkStatus::Inaccessible => "INACCESSIBLE",
        _ => return None,
    })
}

/// Run one queued self-teleport. A player who logged off in between is skipped.
fn run_pending(host: &mut dyn ServerHost, pending: Pending, chunks: &Mutex<ChunkTable>) {
    match pending {
        Pending::Teleport {
            player,
            name,
            dimension,
            pos,
        } => {
            if player.name(host).is_none() {
                return;
            }
            let target = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
            if player
                .entity()
                .teleport_to_level(host, dimension, target, None)
            {
                let line = teleported_message(&name, dimension, pos);
                let _ = player.tell(host, Text::literal(line));
            } else {
                let line = teleport_failed_message(&name);
                let _ = player.tell(host, Text::literal(line));
            }
        }
        Pending::Unstuck { player, name } => {
            let Some(dimension) = player.dimension(host).map(|id| id.to_string()) else {
                return;
            };
            let Some([x, _, z]) = player.entity().position(host) else {
                return;
            };
            let block_x = x.floor() as i32;
            let block_z = z.floor() as i32;
            let column = sample_column(host, &dimension, block_x, block_z);
            let Some(y) = safe_spot(&column) else {
                let line = no_safe_spot_message(&name);
                let _ = player.tell(host, Text::literal(line));
                return;
            };
            // `/tp` with `.5` coordinates centres the player in the block, which
            // is what 0.1.0's console line did.
            let target = [
                f64::from(block_x) + 0.5,
                f64::from(y),
                f64::from(block_z) + 0.5,
            ];
            if player
                .entity()
                .teleport_to_level(host, &dimension, target, None)
            {
                let line = unstuck_message(&name, [block_x, y, block_z]);
                let _ = player.tell(host, Text::literal(line));
            } else {
                let line = teleport_failed_message(&name);
                let _ = player.tell(host, Text::literal(line));
            }
        }
        Pending::ChunksByLocation {
            player,
            dimension,
            loc,
            tic,
            scoped,
            all_levels,
        } => {
            if player.name(host).is_none() {
                return;
            }
            if all_levels {
                // Sectioned per-level composition: each level read with the
                // same proven route as its scoped form, joined by markers
                // so a coordinate in two levels stays attributed to both.
                let sections: Vec<(&str, String)> = DIMENSIONS
                    .iter()
                    .map(|(_, id)| (*id, String::new()))
                    .collect();
                let mut bodies: Vec<Option<String>> = Vec::new();
                if let Some(tic) = &tic {
                    for (_, id) in DIMENSIONS {
                        let body = host.level(id).and_then(|level| {
                            let loaded = level.loaded_chunks(host)?;
                            let owned: Vec<((i32, i32), Vec<String>)> = loaded
                                .iter()
                                .filter_map(|chunk| {
                                    let pos = chunk.pos();
                                    let words = chunk
                                        .tickets(host)?
                                        .iter()
                                        .filter_map(|ticket| ticket_word(&ticket.kind))
                                        .map(ToOwned::to_owned)
                                        .collect();
                                    Some(((pos[0], pos[1]), words))
                                })
                                .collect();
                            let word_lists: Vec<Vec<&str>> = owned
                                .iter()
                                .map(|(_, words)| words.iter().map(String::as_str).collect())
                                .collect();
                            let refs: Vec<((i32, i32), &[&str])> = owned
                                .iter()
                                .zip(&word_lists)
                                .map(|((pos, _), words)| (*pos, words.as_slice()))
                                .collect();
                            ticket_reply(tic, &chunks_with_ticket(&refs, tic))
                        });
                        bodies.push(body);
                    }
                } else if let Some(loc) = &loc {
                    for (_, id) in DIMENSIONS {
                        let with_words: Vec<((i32, i32), &'static str)> = host
                            .level(id)
                            .and_then(|level| level.loaded_chunks(host))
                            .map(|loaded| {
                                loaded
                                    .iter()
                                    .filter_map(|chunk| {
                                        let word = status_word(chunk, host)?;
                                        let pos = chunk.pos();
                                        Some(((pos[0], pos[1]), word))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        bodies.push(Some(location_reply(
                            loc,
                            &chunks_with_location(&with_words, loc),
                        )));
                    }
                } else {
                    let Some([x, y, z]) = player.entity().position(host) else {
                        return;
                    };
                    let origin =
                        chunk_of_block([x.floor() as i32, y.floor() as i32, z.floor() as i32]);
                    let table = chunks
                        .lock()
                        .expect("the crashutilities chunk table is held for one short step");
                    for (_, id) in DIMENSIONS {
                        let total = table.loaded_count(id);
                        let nearest = table.nearest(id, origin, CHUNK_LIST_LIMIT);
                        bodies.push(Some(chunks_reply(id, total, &nearest)));
                    }
                }
                let refs: Vec<(&str, Option<&str>)> = sections
                    .iter()
                    .zip(&bodies)
                    .map(|((id, _), body)| (*id, body.as_deref()))
                    .collect();
                let _ = player.tell(host, Text::literal(level_sections(&refs)));
                return;
            }
            if let Some(tic) = &tic {
                // Faithful byTicket form: live chunks of the caller's level,
                // each chunk's direct ticket kinds mapped to upstream words
                // (runtime stays pure). Chunks whose ticket read fails are
                // skipped, not counted as `no_ticket`. No match at all is
                // upstream's silent return: nothing is sent.
                let owned: Vec<((i32, i32), Vec<String>)> = (if scoped {
                    host.level(&dimension)
                } else {
                    player.level(host)
                })
                .and_then(|level| level.loaded_chunks(host))
                .map(|loaded| {
                    loaded
                        .iter()
                        .filter_map(|chunk| {
                            let pos = chunk.pos();
                            let words = chunk
                                .tickets(host)?
                                .iter()
                                .filter_map(|ticket| ticket_word(&ticket.kind))
                                .map(ToOwned::to_owned)
                                .collect();
                            Some(((pos[0], pos[1]), words))
                        })
                        .collect()
                })
                .unwrap_or_default();
                let word_lists: Vec<Vec<&str>> = owned
                    .iter()
                    .map(|(_, words)| words.iter().map(String::as_str).collect())
                    .collect();
                let refs: Vec<((i32, i32), &[&str])> = owned
                    .iter()
                    .zip(&word_lists)
                    .map(|((pos, _), words)| (*pos, words.as_slice()))
                    .collect();
                let matching = chunks_with_ticket(&refs, tic);
                if let Some(line) = ticket_reply(tic, &matching) {
                    let _ = player.tell(host, Text::literal(line));
                }
                return;
            }
            if let Some(loc) = &loc {
                // Faithful form: live chunks of the caller's level, each
                // chunk's full-status word mapped here (runtime stays pure),
                // filtered by the exact word. No level / no chunks reads as
                // upstream's header-only reply for an unmatched word.
                let with_words: Vec<((i32, i32), &'static str)> = (if scoped {
                    host.level(&dimension)
                } else {
                    player.level(host)
                })
                .and_then(|level| level.loaded_chunks(host))
                .map(|loaded| {
                    loaded
                        .iter()
                        .filter_map(|chunk| {
                            let word = match chunk.full_status(host)? {
                                mod_api::FullChunkStatus::Full => "FULL",
                                mod_api::FullChunkStatus::BlockTicking => "BLOCK_TICKING",
                                mod_api::FullChunkStatus::EntityTicking => "ENTITY_TICKING",
                                mod_api::FullChunkStatus::Inaccessible => "INACCESSIBLE",
                                // Future variants have no upstream word yet.
                                _ => return None,
                            };
                            let pos = chunk.pos();
                            Some(((pos[0], pos[1]), word))
                        })
                        .collect()
                })
                .unwrap_or_default();
                let matching = chunks_with_location(&with_words, loc);
                let line = location_reply(loc, &matching);
                let _ = player.tell(host, Text::literal(line));
                return;
            }
            let Some([x, y, z]) = player.entity().position(host) else {
                return;
            };
            let origin = chunk_of_block([x.floor() as i32, y.floor() as i32, z.floor() as i32]);
            // Snapshot under the lock, print unlocked (the entity-table rule).
            // One joined message: per-line bursts arrive collapsed to their
            // first line at this pin (measured in game).
            let (total, nearest) = {
                let table = chunks
                    .lock()
                    .expect("the crashutilities chunk table is held for one short step");
                let total = table.loaded_count(&dimension);
                let nearest = table.nearest(&dimension, origin, CHUNK_LIST_LIMIT);
                (total, nearest)
            };
            let line = chunks_reply(&dimension, total, &nearest);
            let _ = player.tell(host, Text::literal(line));
        }
    }
}

/// Sample the player's whole column. A block that cannot be read (an unloaded
/// chunk, a position outside the world) is neither solid nor passable, so it never
/// becomes a landing spot and breaks the column as 0.1.0's gap rule did.
fn sample_column(host: &mut dyn ServerHost, dimension: &str, x: i32, z: i32) -> Vec<ColumnBlock> {
    let Some(level) = host.level(dimension) else {
        return Vec::new();
    };
    let (min_y, max_y) = dimension_bounds(dimension);
    let mut column = Vec::with_capacity((max_y - min_y) as usize);
    for y in (min_y..max_y).rev() {
        let pos = [x, y, z];
        let Some(state) = level.block_state(host, pos) else {
            column.push(ColumnBlock {
                y,
                solid: false,
                passable: false,
            });
            continue;
        };
        // 0.1.0 asked the block facts for a full cube; the state's own collision
        // shape is the rule a player actually stands on, so a slab or a pane is
        // solid here and a landing spot is never inside one.
        let solid = level
            .block_shape(host, state, pos, BlockShapeKind::Collision)
            .is_some_and(|boxes| !boxes.is_empty());
        let fluid = level
            .fluid_height(host, pos)
            .is_some_and(|height| height > 0.0);
        column.push(ColumnBlock {
            y,
            solid,
            passable: !solid && !fluid,
        });
    }
    column
}

/// The item entities of `dimension`: the level's own list, the box covering it.
fn item_entities(host: &mut dyn ServerHost, dimension: &str) -> Vec<EntityRef> {
    let Some(level) = host.level(dimension) else {
        return Vec::new();
    };
    let Some(entities) = level.entities_in(host, [-ITEM_BOX; 3], [ITEM_BOX; 3]) else {
        return Vec::new();
    };
    entities
        .into_iter()
        .filter(|entity| host.item_entity(*entity).is_some())
        .collect()
}

/// Count the item entities of `dimension`.
fn count_items(host: &mut dyn ServerHost, dimension: &str) -> usize {
    item_entities(host, dimension).len()
}

/// Remove every item entity in `dimension`, returning how many went.
fn clear_items(host: &mut dyn ServerHost, dimension: &str) -> usize {
    let mut removed = 0;
    for entity in item_entities(host, dimension) {
        if entity.discard(host) {
            removed += 1;
        }
    }
    removed
}

/// Remove every tracked entity of `dimension` matching `filter`; returns how many
/// went. Everything leaves without loot (`Entity.discard`), as upstream's `e
/// remove` does.
///
/// The table's lock is **not** held across `discard`: a removal fires
/// `entity_leave_level`, whose handler locks the same table, so holding it there would
/// deadlock the server thread (the harness saw the whole server stop answering). The ids are
/// read under the lock, then each `discard` runs unlocked and the table is pruned afterwards.
fn remove_entities(
    host: &mut dyn ServerHost,
    tracked: &Mutex<BTreeMap<u32, (String, String)>>,
    dimension: &str,
    filter: &str,
) -> usize {
    // Item entities are the level's own list; the item helper is their removal
    // path, exactly as `/cu e remove items` uses it.
    if kind_matches("minecraft:item", filter) {
        return clear_items(host, dimension);
    }
    let ids = matching_ids(host, &lock_tracked(tracked), dimension, filter);
    let mut removed = 0;
    for id in ids {
        let Some(entity) = host.entity(id) else {
            forget(&mut lock_tracked(tracked), id);
            continue;
        };
        if entity.discard(host) {
            forget(&mut lock_tracked(tracked), id);
            removed += 1;
        } else if host.entity(id).is_none() {
            // Gone since it last ticked (died, unloaded): forget it.
            forget(&mut lock_tracked(tracked), id);
        }
    }
    removed
}

/// The tracked table's lock, for the free helpers below.
fn lock_tracked<'a>(
    tracked: &'a Mutex<BTreeMap<u32, (String, String)>>,
) -> MutexGuard<'a, BTreeMap<u32, (String, String)>> {
    tracked
        .lock()
        .expect("the crashutilities entity table is held for one short step")
}

/// Print each matching entity's saved NBT as SNBT, one chat line each; returns
/// how many were printed.
fn entity_data(
    host: &mut dyn ServerHost,
    tracked: &mut BTreeMap<u32, (String, String)>,
    dimension: &str,
    filter: &str,
) -> usize {
    let ids = matching_ids(host, tracked, dimension, filter);
    let mut printed = 0;
    for id in ids {
        let Some(kind) = tracked.get(&id).map(|(_, kind)| kind.clone()) else {
            continue;
        };
        let Some(entity) = host.entity(id) else {
            tracked.remove(&id);
            continue;
        };
        let Some(nbt) = entity.nbt(host) else {
            continue;
        };
        let text = nbt_text::to_snbt(&Tag::Compound(nbt));
        feedback(
            host,
            &entity_data_message(id, &kind, &short(&text, NBT_LINE)),
        );
        printed += 1;
    }
    printed
}

/// List the entities of `dimension` whose **custom** name holds `needle`
/// (case-insensitive); returns how many were found.
fn find_entities(
    host: &mut dyn ServerHost,
    tracked: &mut BTreeMap<u32, (String, String)>,
    dimension: &str,
    needle: &str,
) -> usize {
    let ids: Vec<u32> = tracked
        .iter()
        .filter(|(_, (known, _))| known == dimension)
        .map(|(id, _)| *id)
        .collect();
    let needle = needle.to_lowercase();
    let mut found = 0;
    for id in ids {
        let Some(kind) = tracked.get(&id).map(|(_, kind)| kind.clone()) else {
            continue;
        };
        let Some(entity) = host.entity(id) else {
            tracked.remove(&id);
            continue;
        };
        // A custom name only: `EntityRef::name` falls back to the type's name,
        // which would make `/cu e find sheep` list every sheep.
        let Some(name) = entity.nbt(host).as_ref().and_then(nbt_text::custom_name) else {
            continue;
        };
        if !name.to_lowercase().contains(&needle) {
            continue;
        }
        let pos = entity.position(host).unwrap_or([0.0; 3]);
        feedback(
            host,
            &entity_found_message(id, &kind, pos, Some(name.as_str())),
        );
        found += 1;
    }
    found
}

/// The tracked ids of `dimension` whose kind matches `filter`.
fn matching_ids(
    host: &mut dyn ServerHost,
    tracked: &BTreeMap<u32, (String, String)>,
    dimension: &str,
    filter: &str,
) -> Vec<u32> {
    tracked
        .iter()
        .filter(|(_, (known, _))| known == dimension)
        .filter(|(id, (_, kind))| kind_matches_filter(host, **id, kind, filter))
        .map(|(id, _)| *id)
        .collect()
}

/// `hostile` is every monster category; anything else is a kind (a bare word
/// matches the `minecraft:` kind of the same name).
fn kind_matches_filter(host: &mut dyn ServerHost, id: u32, kind: &str, filter: &str) -> bool {
    if filter == "hostile" {
        host.entity(id)
            .and_then(|entity| entity.classification(host))
            .is_some_and(|category| category == MobCategory::Monster)
    } else {
        kind_matches(kind, filter)
    }
}

/// A chat line to whoever ran the command.
fn feedback(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> BTreeMap<u32, (String, String)> {
        BTreeMap::from([
            (
                1,
                (
                    "minecraft:overworld".to_owned(),
                    "minecraft:zombie".to_owned(),
                ),
            ),
            (
                2,
                (
                    "minecraft:overworld".to_owned(),
                    "minecraft:item".to_owned(),
                ),
            ),
            (
                3,
                (
                    "minecraft:the_nether".to_owned(),
                    "minecraft:piglin".to_owned(),
                ),
            ),
        ])
    }

    #[test]
    fn a_despawned_entity_is_forgotten() {
        let mut tracked = table();
        forget(&mut tracked, 2);
        assert!(!tracked.contains_key(&2), "the despawned id is gone");
        assert_eq!(tracked.len(), 2, "the others stay");
        forget(&mut tracked, 99);
        assert_eq!(tracked.len(), 2, "forgetting an absent id changes nothing");
    }

    #[test]
    fn a_level_unload_forgets_only_that_dimension() {
        let mut tracked = table();
        forget_dimension(&mut tracked, "minecraft:overworld");
        assert_eq!(tracked.len(), 1, "only the nether's entity is left");
        assert!(tracked.contains_key(&3));
    }

    #[test]
    fn a_world_start_or_close_resets_the_table() {
        let mut tracked = table();
        forget_world(&mut tracked);
        assert!(tracked.is_empty(), "no stale entity survives a world");
    }

    #[test]
    fn command_line_reinserts_the_dimension_argument_after_chunks() {
        let arg = |name: &str, value: CommandArgumentValue| {
            mod_api::CommandArgument::new(name.to_owned(), value)
        };
        let scoped = CommandInvocation::new(
            vec![
                "cu".to_owned(),
                "chunks".to_owned(),
                "bylocation".to_owned(),
            ],
            vec![
                arg(
                    "dimension",
                    CommandArgumentValue::String("the_nether".to_owned()),
                ),
                arg("loc", CommandArgumentValue::String("FULL".to_owned())),
            ],
            mod_api::DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(
            command_line(&scoped),
            "cu chunks the_nether bylocation FULL"
        );
        // tp's dimension argument stays trailing (no `chunks` literal).
        let tp = CommandInvocation::new(
            vec!["cu".to_owned(), "tp".to_owned()],
            vec![
                arg(
                    "dimension",
                    CommandArgumentValue::String("the_nether".to_owned()),
                ),
                arg("x", CommandArgumentValue::Integer(1)),
                arg("y", CommandArgumentValue::Integer(2)),
                arg("z", CommandArgumentValue::Integer(3)),
            ],
            mod_api::DimensionKey::OVERWORLD,
            [0.0; 3],
        );
        assert_eq!(command_line(&tp), "cu tp the_nether 1 2 3");
    }
}
