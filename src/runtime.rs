// Crash Utilities for Horizon — command parsing and clear-cycle rules (pure).
//
// Ported from Crash Utilities 9.0.4 (Darkere/CrashUtilities, MIT) for
// Minecraft 1.21.1 NeoForge. Upstream source read for behaviour only; this is a
// clean-room Rust rewrite.
//
// Slice 1: `/cu e remove items` (remove every item entity in the player's
// level) and `/cu help`.
//
// Slice 2: `/cu callItemClear` (the config-driven countdown that clears ground
// items), `/cu tp <dimension> <x> <y> <z>` and `/cu unstuck`. The game glue
// queues the teleports and runs them from `server_tick`, because the pin
// refuses `native_run_command` inside a player hook.
//
// Slice 3: `/cu e remove <type|hostile>`, `/cu e entityData <type>` and
// `/cu e find <name>`, over the entities the glue tracks from
// `entity_tick_pre` (API 146).

/// What a command line asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action<'a> {
    RemoveItems,
    /// `/cu e remove <type>`: every non-player entity of that kind (or
    /// `hostile`) in the acting player's level.
    RemoveEntities {
        filter: &'a str,
    },
    /// `/cu e entityData <type>`: each matching entity's saved NBT.
    EntityData {
        filter: &'a str,
    },
    /// `/cu e find <name>`: entities whose custom name holds `needle`.
    FindEntities {
        needle: &'a str,
    },
    Help,
    /// `/cu chunks bylocation`: the invocation dimension's tracked loaded
    /// chunks, nearest first (see [`ChunkTable`]).
    ChunksByLocation,
    /// `/cu chunks bylocation <loc>`: upstream's status-word filter over the
    /// level's live chunks (`LoadedChunksCommand.java:27-29`).
    ChunksByLocationWord {
        loc: &'a str,
    },
    /// `/cu chunks byticket <tic>`: upstream's ticket-name filter over the
    /// level's live chunks (`LoadedChunksCommand.java:30-32`).
    ChunksByTicket {
        tic: &'a str,
    },
    /// `/cu chunks <dimension> bylocation`: the tracked substitute scoped to
    /// another dimension (`WorldUtils.java:42-56` scope).
    ChunksByLocationIn {
        dimension: &'static str,
    },
    /// `/cu chunks <dimension> bylocation <loc>`: the faithful status filter
    /// scoped to another dimension.
    ChunksByLocationWordIn {
        dimension: &'static str,
        loc: &'a str,
    },
    /// `/cu chunks <dimension> byticket <tic>`: the ticket filter scoped to
    /// another dimension.
    ChunksByTicketIn {
        dimension: &'static str,
        tic: &'a str,
    },
    /// `/cu chunks all bylocation`: the tracked substitute over every level,
    /// sectioned per level (see [`level_sections`]).
    ChunksByLocationAll,
    /// `/cu chunks all bylocation <loc>`: the status filter over every level.
    ChunksByLocationWordAll {
        loc: &'a str,
    },
    /// `/cu chunks all byticket <tic>`: the ticket filter over every level.
    ChunksByTicketAll {
        tic: &'a str,
    },
    /// `/cu blockentity entitydata`: per-type census of the caller's level
    /// (upstream's all-types form, `TileEntityData.java:45-55`).
    BlockEntityData,
    /// `/cu blockentity find <res>`: every block entity of one type in the
    /// caller's level (`FindLoadedTEsCommand.java:36-44`).
    BlockEntityFind {
        res: &'a str,
    },
    /// `/cu blockentity delete <x> <y> <z>`: remove the block entity at an
    /// absolute position in the caller's level (`DeleteTECommand.java:22-25`).
    BlockEntityDelete {
        pos: [i32; 3],
    },
    /// `/cu blockentity <dimension> entitydata`: census of another level
    /// (`AllLoadedTEsCommand.java:20-23` dim child).
    BlockEntityDataIn {
        dimension: &'static str,
    },
    /// `/cu blockentity <dimension> find <res>`: per-type listing of another
    /// level (`FindLoadedTEsCommand.java:30-31` dim child).
    BlockEntityFindIn {
        dimension: &'static str,
        res: &'a str,
    },
    /// `/cu i read <name>`: list an online player's inventory slots
    /// (`InventoryLookCommand.java:18-57`).
    InventoryRead {
        name: &'a str,
    },
    /// `/cu i remove <name> [<slotType>] <slot>`: delete one inventory slot
    /// (`RemoveFromInventorySlotCommand.java:30-87`); `slot_type: None` is
    /// upstream's default `inventory` list.
    InventoryRemove {
        name: &'a str,
        slot_type: Option<&'a str>,
        slot: i64,
    },
    /// `/cu i open <name>`: open the named online player's inventory in a
    /// chest menu (`InventoryOpenCommand.java:25-86`).
    InventoryOpen {
        name: &'a str,
    },
    /// `/cu i enderchest <name>`: open the named online player's ender
    /// chest (`InventoryOpenEnderChestCommand.java:27-88`).
    InventoryOpenEnder {
        name: &'a str,
    },
    /// `callItemClear` (and the lowercase spelling the pin's command tree
    /// accepts as a literal).
    CallItemClear,
    /// A well-formed teleport. `dimension` is the canonical id.
    Teleport {
        dimension: &'static str,
        pos: [i32; 3],
    },
    /// `/cu tp <name> <x> <y> <z> [<dimension>]`: teleport the named ONLINE
    /// player (`TeleportCommand.java:26-33`). `dimension: None` defaults to
    /// the target's current level at tick time. A bare first word that is
    /// neither a known dimension nor an online player keeps the published
    /// `Unknown dimension <word>` refusal (glue decision); a profile-known
    /// offline name gets upstream's `Unable to read source player data`.
    TeleportNamed {
        name: &'a str,
        dimension: Option<&'static str>,
        pos: [i32; 3],
    },
    /// `/cu tp <name> <other>`: teleport the named online player to the
    /// other online player's position (`TeleportCommand.java:31-33,68-83`).
    TeleportNear {
        name: &'a str,
        other: &'a str,
    },
    Unstuck,
    /// `/cu unstuck <name>`: move the named ONLINE player to the world spawn.
    UnstuckNamed {
        name: &'a str,
    },
    /// `tp` named a dimension this pin does not have.
    BadDimension(&'a str),
    /// A recognised command with unusable arguments.
    Usage(&'static str),
    Unknown,
}

/// The roots upstream registers (`CommandUtils.java:21`, `CrashUtils.java:107`).
pub const ROOTS: [&str; 2] = ["cu", "crashutilities"];

/// The dimensions the pin knows (`native_server_block` resolves exactly these).
pub const DIMENSIONS: [(&str, &str); 3] = [
    ("overworld", "minecraft:overworld"),
    ("the_nether", "minecraft:the_nether"),
    ("the_end", "minecraft:the_end"),
];

/// Usage line for a malformed `/cu tp`.
pub const TP_USAGE: &str = "usage: /cu tp <overworld|the_nether|the_end> <x> <y> <z>";

/// Usage line for a malformed `/cu unstuck <name>`.
pub const UNSTUCK_USAGE: &str = "usage: /cu unstuck [<name>]";

/// Usage line for a malformed `/cu e …`.
pub const ENTITY_USAGE: &str =
    "usage: /cu e remove <type|hostile> | /cu e entityData <type> | /cu e find <name>";

/// Usage line for a malformed `/cu chunks …` command.
pub const CHUNKS_USAGE: &str = "usage: /cu chunks bylocation [<loc>] | /cu chunks byticket <tic>";

/// How many nearest chunks `/cu chunks bylocation` prints at most.
pub const CHUNK_LIST_LIMIT: usize = 64;

/// Usage line for a malformed `/cu blockentity …` command.
pub const BLOCKENTITY_USAGE: &str = "usage: /cu blockentity entitydata | /cu blockentity find <type> | /cu blockentity delete <x> <y> <z>";

/// Usage line for a malformed `/cu i …` command.
pub const INVENTORY_USAGE: &str = "usage: /cu i read <name> | /cu i remove <name> [<inventory|armor|offhand>] <slot> | /cu i open <name> | /cu i enderchest <name>";

/// The canonical id of a dimension word, with or without `minecraft:`.
pub fn dimension_id(word: &str) -> Option<&'static str> {
    let bare = word.strip_prefix("minecraft:").unwrap_or(word);
    DIMENSIONS
        .iter()
        .find(|(name, _)| *name == bare)
        .map(|(_, id)| *id)
}

/// Parse a command line (no leading slash, as the hook receives it).
pub fn parse(line: &str) -> Action<'_> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((root, rest)) = words.split_first() else {
        return Action::Unknown;
    };
    if !ROOTS.contains(root) || rest.is_empty() {
        return Action::Unknown;
    }
    if rest == ["help"] {
        return Action::Help;
    }
    if rest == ["callItemClear"] || rest == ["callitemclear"] {
        return Action::CallItemClear;
    }
    if rest == ["unstuck"] {
        return Action::Unstuck;
    }
    if rest.len() == 2 && rest[0] == "unstuck" {
        return match name_word(rest[1]) {
            Some(name) => Action::UnstuckNamed { name },
            None => Action::Usage(UNSTUCK_USAGE),
        };
    }
    let is_entities = matches!(rest[0], "e" | "entities" | "entity");
    if is_entities {
        if rest.len() == 3 && rest[1] == "remove" {
            if rest[2] == "items" {
                return Action::RemoveItems;
            }
            // A kind word (`zombie`, `minecraft:zombie`) or `hostile`.
            return match entity_word(rest[2]) {
                Some(filter) => Action::RemoveEntities { filter },
                None => Action::Usage(ENTITY_USAGE),
            };
        }
        // The tree's literal is lowercase (`entityData` is not a valid
        // literal); both spellings reach the handler.
        if rest.len() == 3 && matches!(rest[1], "entityData" | "entitydata") {
            return match entity_word(rest[2]) {
                Some(filter) => Action::EntityData { filter },
                None => Action::Usage(ENTITY_USAGE),
            };
        }
        if rest.len() == 3 && rest[1] == "find" {
            return match name_word(rest[2]) {
                Some(needle) => Action::FindEntities { needle },
                None => Action::Usage(ENTITY_USAGE),
            };
        }
    }
    if rest[0] == "chunks" {
        // All-levels forms: `chunks all bylocation|byticket ...` (the dim
        // word is the literal `all`, checked before the scoped branch).
        if rest.len() >= 3
            && rest[1] == "all"
            && matches!(
                rest[2],
                "bylocation" | "byLocation" | "byticket" | "byTicket"
            )
        {
            if matches!(rest[2], "bylocation" | "byLocation") {
                if rest.len() == 3 {
                    return Action::ChunksByLocationAll;
                }
                if rest.len() == 4 {
                    return Action::ChunksByLocationWordAll { loc: rest[3] };
                }
                return Action::Usage(CHUNKS_USAGE);
            }
            if rest.len() == 4 {
                return Action::ChunksByTicketAll { tic: rest[3] };
            }
            return Action::Usage(CHUNKS_USAGE);
        }
        // Scoped forms first: `chunks <dim> bylocation|byticket ...` with
        // the dimension word in second position (upstream's tree shape,
        // LoadedChunksCommand.java:24-32). An unrecognised word there is
        // the tp-style refusal, not upstream's silent all-levels fallback.
        if rest.len() >= 3
            && matches!(
                rest[2],
                "bylocation" | "byLocation" | "byticket" | "byTicket"
            )
        {
            let Some(dimension) = dimension_id(rest[1]) else {
                return Action::BadDimension(rest[1]);
            };
            if matches!(rest[2], "bylocation" | "byLocation") {
                if rest.len() == 3 {
                    return Action::ChunksByLocationIn { dimension };
                }
                if rest.len() == 4 {
                    return Action::ChunksByLocationWordIn {
                        dimension,
                        loc: rest[3],
                    };
                }
                return Action::Usage(CHUNKS_USAGE);
            }
            if rest.len() == 4 {
                return Action::ChunksByTicketIn {
                    dimension,
                    tic: rest[3],
                };
            }
            return Action::Usage(CHUNKS_USAGE);
        }
        // The tree's literal is lowercase; both spellings reach the handler
        // (the `callItemClear` precedent). The no-arg form is the tracked
        // substitute; with a word it is upstream's status filter.
        if rest.len() == 2 && matches!(rest[1], "bylocation" | "byLocation") {
            return Action::ChunksByLocation;
        }
        if rest.len() == 3 && matches!(rest[1], "bylocation" | "byLocation") {
            return Action::ChunksByLocationWord { loc: rest[2] };
        }
        if rest.len() == 3 && matches!(rest[1], "byticket" | "byTicket") {
            return Action::ChunksByTicket { tic: rest[2] };
        }
        return Action::Usage(CHUNKS_USAGE);
    }
    if rest[0] == "blockentity" {
        return parse_blockentity(rest);
    }
    if matches!(rest[0], "i" | "inventory") {
        return parse_inventory(rest);
    }
    if rest[0] == "tp" {
        return parse_tp(rest);
    }
    Action::Unknown
}

/// Whether `word` can name an entity kind (lowercase id characters, optionally
/// namespaced) or the `hostile` group.
fn entity_word(word: &str) -> Option<&str> {
    let ok = !word.is_empty()
        && word.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.:-".contains(&byte)
        });
    ok.then_some(word)
}

/// Whether `word` can name an entity to find: a player or custom name, one
/// word (`Alex`, `Flossy_2`).
fn name_word(word: &str) -> Option<&str> {
    let ok = !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte));
    ok.then_some(word)
}

/// Removes the optional `minecraft:` namespace from a kind.
fn bare(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// Whether an entity kind matches a `/cu e remove|entityData` filter: a bare
/// word matches the `minecraft:` kind of the same name, a namespaced one must
/// match exactly.
pub fn kind_matches(kind: &str, filter: &str) -> bool {
    bare(kind) == bare(filter)
}

fn parse_blockentity<'a>(rest: &[&'a str]) -> Action<'a> {
    // Scoped forms first: `blockentity <dim> entitydata|find ...` with the
    // dimension word in second position (upstream's tree shape). An
    // unrecognised word there is the tp-style refusal.
    if rest.len() >= 3 && matches!(rest[2], "entitydata" | "entityData" | "find") {
        let Some(dimension) = dimension_id(rest[1]) else {
            return Action::BadDimension(rest[1]);
        };
        if matches!(rest[2], "entitydata" | "entityData") {
            return if rest.len() == 3 {
                Action::BlockEntityDataIn { dimension }
            } else {
                Action::Usage(BLOCKENTITY_USAGE)
            };
        }
        if rest.len() == 4 {
            return match entity_word(rest[3]) {
                Some(res) => Action::BlockEntityFindIn { dimension, res },
                None => Action::Usage(BLOCKENTITY_USAGE),
            };
        }
        return Action::Usage(BLOCKENTITY_USAGE);
    }
    if rest.len() == 2 && matches!(rest[1], "entitydata" | "entityData") {
        return Action::BlockEntityData;
    }
    if rest.len() == 3 && rest[1] == "find" {
        return match entity_word(rest[2]) {
            Some(res) => Action::BlockEntityFind { res },
            None => Action::Usage(BLOCKENTITY_USAGE),
        };
    }
    if rest.len() == 5 && rest[1] == "delete" {
        let (Ok(x), Ok(y), Ok(z)) = (
            rest[2].parse::<i32>(),
            rest[3].parse::<i32>(),
            rest[4].parse::<i32>(),
        ) else {
            return Action::Usage(BLOCKENTITY_USAGE);
        };
        if !(-30_000_000..=30_000_000).contains(&x)
            || !(-2048..=2048).contains(&y)
            || !(-30_000_000..=30_000_000).contains(&z)
        {
            return Action::Usage(BLOCKENTITY_USAGE);
        }
        return Action::BlockEntityDelete { pos: [x, y, z] };
    }
    Action::Usage(BLOCKENTITY_USAGE)
}

fn parse_inventory<'a>(rest: &[&'a str]) -> Action<'a> {
    // Upstream's tree (`InventoryCommands.java:11-16`): `read`, `remove`,
    // `open`, `enderchest`.
    if rest.len() == 3 && rest[1] == "open" {
        return match name_word(rest[2]) {
            Some(name) => Action::InventoryOpen { name },
            None => Action::Usage(INVENTORY_USAGE),
        };
    }
    if rest.len() == 3 && rest[1] == "enderchest" {
        return match name_word(rest[2]) {
            Some(name) => Action::InventoryOpenEnder { name },
            None => Action::Usage(INVENTORY_USAGE),
        };
    }
    if rest.len() == 3 && rest[1] == "read" {
        return match name_word(rest[2]) {
            Some(name) => Action::InventoryRead { name },
            None => Action::Usage(INVENTORY_USAGE),
        };
    }
    if rest.len() == 4 && rest[1] == "remove" {
        return match (name_word(rest[2]), rest[3].parse::<i64>()) {
            (Some(name), Ok(slot)) => Action::InventoryRemove {
                name,
                slot_type: None,
                slot,
            },
            _ => Action::Usage(INVENTORY_USAGE),
        };
    }
    if rest.len() == 5 && rest[1] == "remove" {
        return match (name_word(rest[2]), rest[4].parse::<i64>()) {
            (Some(name), Ok(slot)) => Action::InventoryRemove {
                name,
                slot_type: Some(rest[3]),
                slot,
            },
            _ => Action::Usage(INVENTORY_USAGE),
        };
    }
    Action::Usage(INVENTORY_USAGE)
}

/// The pin slot number for one of upstream's inventory lists
/// (`InventoryLookCommand.java:31-48`, `RemoveFromInventorySlotCommand.java`):
/// `inventory` is slots 0..36, `armor` list 0..3 (feet..head) is pin
/// 36..40, `offhand` list 0 is pin 40. `None` type is `inventory`.
/// Anything past its list (or an unknown type such as a Curios slot) has
/// no number.
pub fn inventory_slot_number(slot_type: Option<&str>, slot: i64) -> Option<u32> {
    let slot = u32::try_from(slot).ok()?;
    match slot_type.unwrap_or("inventory") {
        "inventory" => (slot < 36).then_some(slot),
        "armor" => (slot < 4).then_some(36 + slot),
        "offhand" => (slot == 0).then_some(40),
        _ => None,
    }
}

/// The `i read` reply (`InventoryLookCommand.java:31-48`): the `Offhand`,
/// `Armor` and `Inventory` headers always print, then one `[index] <id>`
/// line per non-empty stack in that section. Upstream prints the item's
/// display name on a clickable line; the pin renders the item id as plain
/// text (recorded deviation).
pub fn inventory_read_reply(entries: &[(u32, String)]) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("Offhand".to_owned());
    for (slot, id) in entries.iter().filter(|(slot, _)| *slot == 40) {
        let _ = slot;
        lines.push(format!("[0] {id}"));
    }
    lines.push("Armor".to_owned());
    for (slot, id) in entries.iter().filter(|(slot, _)| (36..40).contains(slot)) {
        lines.push(format!("[{}] {id}", slot - 36));
    }
    lines.push("Inventory".to_owned());
    for (slot, id) in entries.iter().filter(|(slot, _)| *slot < 36) {
        lines.push(format!("[{slot}] {id}"));
    }
    lines.join("\n")
}

/// The successful `i remove` line (`RemoveFromInventorySlotCommand.java:80`:
/// the display name copy plus this suffix; the port prints the item id).
pub fn inventory_removed_message(id: &str, name: &str) -> String {
    format!("{id} has been deleted from {name}'s InventorySlot")
}

/// The failed `i remove` line, upstream's exact text including its missing
/// space (`RemoveFromInventorySlotCommand.java:82`).
pub fn inventory_remove_failed_message(slot: i64) -> String {
    format!("Failed to delete item from slot{slot}, slot is empty?")
}

/// The `i open` refusal for a name no profile knows
/// (`InventoryOpenCommand.java:34-48`: upstream's `Cannot find Player`).
pub fn cannot_find_player_message() -> &'static str {
    "Cannot find Player"
}

/// The `i open` refusal for a known profile whose saved data cannot be
/// loaded here (`InventoryOpenCommand.java:34-48`).
pub fn cannot_load_player_message() -> &'static str {
    "Cannot load playerData"
}

/// The `i open` refusal when the command source is not a player
/// (`InventoryOpenCommand.java:29-32`).
pub fn open_player_only_message() -> &'static str {
    "You need to be a player to use this command, consider using \"cu inventory read\" instead"
}

/// Rows of the chest used to show another player's container: upstream's
/// `GENERIC_9x4` over the main inventory and `GENERIC_9x3` over the ender
/// chest (`InventoryOpenCommand.java:63-82`,
/// `InventoryOpenEnderChestCommand.java:60-82`).
pub fn open_menu_rows(ender: bool) -> u8 {
    if ender { 3 } else { 4 }
}

/// Slots the shown chest carries: the 36 main-inventory slots, or the 27
/// ender-chest slots.
pub fn open_menu_slot_count(ender: bool) -> usize {
    usize::from(open_menu_rows(ender)) * 9
}

/// The write-through diff for one copied menu slot set: indexes whose item
/// id changed between the snapshot taken at open and the menu's current
/// contents, in order, `None` = emptied. The glue also writes count-only
/// changes (same id, different count) itself; this rule names the
/// id-level changes.
pub fn menu_sync_writes<'a>(
    before: &[Option<&'a str>],
    after: &[Option<&'a str>],
) -> Vec<(usize, Option<&'a str>)> {
    before
        .iter()
        .zip(after.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, (_, after))| (index, *after))
        .collect()
}

/// The block-entity box covering one chunk (maxima exclusive), for
/// `LevelRef::block_entities` (one chunk stays far under its 64-chunk cap).
pub fn chunk_box(chunk: [i32; 2], min_y: i32, height: i32) -> ([i32; 3], [i32; 3]) {
    (
        [chunk[0] * 16, min_y, chunk[1] * 16],
        [chunk[0] * 16 + 16, min_y + height, chunk[1] * 16 + 16],
    )
}

/// Per-type counts over one snapshot, ascending by count then id, non-empty
/// types only (`TileEntityData.java:47` order; upstream's HashMap order is
/// unspecified beyond ascending count).
pub fn be_census(bes: &[([i32; 3], &str)]) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (_, id) in bes {
        *counts.entry(id).or_default() += 1;
    }
    let mut groups: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(id, n)| (id.to_owned(), n))
        .collect();
    groups.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    groups
}

/// The `entitydata` reply (`<id> Count <n>` lines, upstream
/// `CommandUtils.java:62-70` minus its dead ticking suffix), or `None` when
/// the census is empty (upstream prints nothing then).
pub fn be_census_reply(groups: &[(String, usize)]) -> Option<String> {
    if groups.is_empty() {
        return None;
    }
    Some(
        groups
            .iter()
            .map(|(id, n)| format!("{id} Count {n}"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// The `find` reply: one ` - [x,y,z]` line per matching block entity
/// (upstream `CommandUtils.java:49-60` text form), or `None` on no match
/// (upstream dereferences null there; the port stays silent).
pub fn be_find_reply(bes: &[([i32; 3], &str)], res: &str) -> Option<String> {
    let lines: Vec<String> = bes
        .iter()
        .filter(|(_, id)| kind_matches(id, res))
        .map(|(pos, _)| format!(" - [{},{},{}]", pos[0], pos[1], pos[2]))
        .collect();
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

/// The `<x> <y> <z>` block position in words 2..5, within vanilla's world
/// border and height limits (a teleport no level can hold is refused).
fn tp_position(rest: &[&str]) -> Option<[i32; 3]> {
    let (Ok(x), Ok(y), Ok(z)) = (
        rest[2].parse::<i32>(),
        rest[3].parse::<i32>(),
        rest[4].parse::<i32>(),
    ) else {
        return None;
    };
    if !(-30_000_000..=30_000_000).contains(&x)
        || !(-2048..=2048).contains(&y)
        || !(-30_000_000..=30_000_000).contains(&z)
    {
        return None;
    }
    Some([x, y, z])
}

fn parse_tp<'a>(rest: &[&'a str]) -> Action<'a> {
    // `tp <name> <other>` (upstream's sibling `otherPlayer` argument).
    if rest.len() == 3 {
        return match (name_word(rest[1]), name_word(rest[2])) {
            (Some(name), Some(other)) => Action::TeleportNear { name, other },
            _ => Action::Usage(TP_USAGE),
        };
    }
    if rest.len() == 5 {
        // The published self form wins for a known dimension word.
        if let Some(dimension) = dimension_id(rest[1]) {
            return match tp_position(rest) {
                Some(pos) => Action::Teleport { dimension, pos },
                None => Action::Usage(TP_USAGE),
            };
        }
        // A namespaced word cannot be a player name: the dimension refusal.
        if rest[1].contains(':') {
            return Action::BadDimension(rest[1]);
        }
        // A bare word is the named-player candidate; the tick-time lookup
        // decides online / offline-known / unknown-dimension.
        return match (name_word(rest[1]), tp_position(rest)) {
            (Some(name), Some(pos)) => Action::TeleportNamed {
                name,
                dimension: None,
                pos,
            },
            _ => Action::Usage(TP_USAGE),
        };
    }
    if rest.len() == 6 {
        let Some(dimension) = dimension_id(rest[5]) else {
            return Action::BadDimension(rest[5]);
        };
        return match (name_word(rest[1]), tp_position(rest)) {
            (Some(name), Some(pos)) => Action::TeleportNamed {
                name,
                dimension: Some(dimension),
                pos,
            },
            _ => Action::Usage(TP_USAGE),
        };
    }
    Action::Usage(TP_USAGE)
}

/// Help lines for the commands this slice actually implements (upstream's own
/// list is stale and advertises commands that are not ported).
pub const HELP: [&str; 23] = [
    "Crash Utilities:",
    "  /cu e remove items - remove every item entity in your level",
    "  /cu e remove <type|hostile> - remove every entity of that kind",
    "  /cu e entityData <type> - print each matching entity's saved NBT",
    "  /cu e find <name> - list entities whose custom name holds <name>",
    "  /cu chunks bylocation [<loc>] - list loaded chunks in your level, nearest first or by status word",
    "  /cu chunks byticket <tic> - list loaded chunks carrying that ticket type",
    "  /cu chunks <dimension> bylocation|byticket - same, in that dimension",
    "  /cu chunks all bylocation [<loc>]|byticket <tic> - same, in every dimension",
    "  /cu blockentity [<dimension>] entitydata|find <type> - list block entities, there or here",
    "  /cu blockentity delete <x> <y> <z> - remove the block entity there",
    "  /cu i read <name> - list a player's offhand, armor and inventory slots",
    "  /cu i remove <name> [<inventory|armor|offhand>] <slot> - delete that slot's item",
    "  /cu i open <name> - open a player's inventory in a chest menu",
    "  /cu i enderchest <name> - open a player's ender chest in a chest menu",
    "  /cu callItemClear - count items and clear them after the configured countdown",
    "  /cu tp <overworld|the_nether|the_end> <x> <y> <z> - teleport yourself",
    "  /cu tp <name> <x> <y> <z> [<dimension>] - teleport that online player",
    "  /cu tp <name> <other> - teleport that online player to the other's position",
    "  /cu unstuck - move yourself to the world spawn",
    "  /cu unstuck <name> - move that online player to the world spawn",
    "  /cu help - this message",
    "  (aliases: /crashutilities, /cu entities, /cu entity)",
];

/// The loaded chunks the glue has seen come and go, per dimension.
///
/// Fed by `chunk_load`/`chunk_unload` (dimension + `[x, z]` in chunks); the
/// events carry no chunk status or ticket, so upstream's status-word filter
/// (`byLocation <loc>`, `LoadedChunkData.java:125-139`) cannot be driven from
/// them. The port's recorded substitute lists the tracked set nearest-first.
#[derive(Clone, Debug, Default)]
pub struct ChunkTable {
    by_dimension: std::collections::BTreeMap<String, std::collections::BTreeSet<(i32, i32)>>,
}

impl ChunkTable {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember `chunk` of `dimension` as loaded (a repeat load is a no-op).
    pub fn mark_loaded(&mut self, dimension: &str, chunk: [i32; 2]) {
        self.by_dimension
            .entry(dimension.to_owned())
            .or_default()
            .insert((chunk[0], chunk[1]));
    }

    /// Forget `chunk` of `dimension` (it unloaded); absent entries are a no-op.
    pub fn mark_unloaded(&mut self, dimension: &str, chunk: [i32; 2]) {
        let Some(chunks) = self.by_dimension.get_mut(dimension) else {
            return;
        };
        chunks.remove(&(chunk[0], chunk[1]));
        if chunks.is_empty() {
            self.by_dimension.remove(dimension);
        }
    }

    /// Forget every chunk of `dimension` (its level unloaded).
    pub fn forget_dimension(&mut self, dimension: &str) {
        self.by_dimension.remove(dimension);
    }

    /// Forget every chunk of every dimension (world close / new world).
    pub fn reset_all(&mut self) {
        self.by_dimension.clear();
    }

    /// How many chunks of `dimension` are tracked as loaded.
    pub fn loaded_count(&self, dimension: &str) -> usize {
        self.by_dimension
            .get(dimension)
            .map_or(0, |chunks| chunks.len())
    }

    /// The tracked chunks of `dimension` nearest `origin` (chunk coords),
    /// by squared euclidean distance, ties by `(x, z)`, capped at `limit`.
    pub fn nearest(&self, dimension: &str, origin: [i32; 2], limit: usize) -> Vec<(i32, i32)> {
        let Some(chunks) = self.by_dimension.get(dimension) else {
            return Vec::new();
        };
        let mut sorted: Vec<(i64, i32, i32)> = chunks
            .iter()
            .map(|&(x, z)| {
                let dx = i64::from(x) - i64::from(origin[0]);
                let dz = i64::from(z) - i64::from(origin[1]);
                (dx * dx + dz * dz, x, z)
            })
            .collect();
        sorted.sort_unstable();
        sorted.truncate(limit);
        sorted.into_iter().map(|(_, x, z)| (x, z)).collect()
    }
}

/// The chunk holding block position `pos` (16x16 blocks, floor division).
pub fn chunk_of_block(pos: [i32; 3]) -> [i32; 2] {
    [pos[0].div_euclid(16), pos[2].div_euclid(16)]
}

/// The header `/cu chunks bylocation` prints before the chunk lines.
pub fn chunks_header(dimension: &str, total: usize, shown: usize) -> String {
    format!("Chunks in {dimension}: {total} loaded, showing nearest {shown}")
}

/// One `/cu chunks bylocation` line: the chunk's `x, z` (vanilla's
/// `ChunkPos.toString` form, `LoadedChunkData.java:137`).
pub fn chunk_line(chunk: (i32, i32)) -> String {
    format!("{}, {}", chunk.0, chunk.1)
}

/// The whole `/cu chunks bylocation` reply as one message: header then one
/// chunk per line. Sent as a single feedback call because a burst of
/// per-line feedback calls in one command invocation arrives collapsed to
/// its first line at this pin (measured in game: header only).
pub fn chunks_reply(dimension: &str, total: usize, nearest: &[(i32, i32)]) -> String {
    let mut reply = chunks_header(dimension, total, nearest.len());
    for chunk in nearest {
        reply.push('\n');
        reply.push_str(&chunk_line(*chunk));
    }
    reply
}

/// The header upstream's `byLocation` reply prints for every word, matched
/// or not (`LoadedChunkData.java:126`).
pub fn location_header(loc: &str) -> String {
    format!("Chunks with LocationType {loc}")
}

/// The chunks whose status word is exactly `loc` (case-sensitive, upstream's
/// map-key match at `LoadedChunkData.java:127`), in the caller's order.
pub fn chunks_with_location(chunks: &[((i32, i32), &str)], loc: &str) -> Vec<(i32, i32)> {
    chunks
        .iter()
        .filter(|(_, word)| *word == loc)
        .map(|(chunk, _)| *chunk)
        .collect()
}

/// The upstream ticket word for a pin ticket `kind`, measured at the pin
/// (see the gate log in notes): the simulation ticket at the player's own
/// chunk is upstream's direct `player` ticket; the pin-only propagated
/// kinds (`player_loading`, `viewed`) have no upstream word and never match;
/// every other kind (portal, dragon, forced, mod-controller ids) is its own
/// upstream word.
pub fn ticket_word(kind: &str) -> Option<&str> {
    match kind {
        "player_simulation" => Some("player"),
        "player_loading" | "viewed" => None,
        other => Some(other),
    }
}

/// The chunks carrying ticket word `tic` (exact, case-sensitive), or — for
/// `no_ticket` — the chunks carrying no mapped ticket word at all (upstream's
/// empty-ticket bucket, `LoadedChunkData.java:96`).
pub fn chunks_with_ticket(chunks: &[((i32, i32), &[&str])], tic: &str) -> Vec<(i32, i32)> {
    chunks
        .iter()
        .filter(|(_, words)| {
            if tic == "no_ticket" {
                words.is_empty()
            } else {
                words.contains(&tic)
            }
        })
        .map(|(chunk, _)| *chunk)
        .collect()
}

/// Upstream's whole `byTicket` reply as one message (`LoadedChunkData.java:
/// 141-146`): the header plus one `<x>, <z>` line per match — or `None` when
/// nothing matches, upstream's silent return (`:143`).
/// Join per-level reply bodies into one all-levels message: a
/// `[<dimension>]` marker per level, then that level's own reply body
/// verbatim (nothing for a silent level). The same coordinate in two
/// levels therefore appears in both sections — upstream's merged maps
/// (`LoadedChunkData.java:23-27`) would conflate it into one entry; the
/// sectioned form is this port's recorded no-conflation composition.
pub fn level_sections(sections: &[(&str, Option<&str>)]) -> String {
    let mut joined = String::new();
    for (dimension, body) in sections {
        if !joined.is_empty() {
            joined.push('\n');
        }
        joined.push_str(&format!("[{dimension}]"));
        if let Some(body) = body {
            joined.push('\n');
            joined.push_str(body);
        }
    }
    joined
}

pub fn ticket_reply(tic: &str, chunks: &[(i32, i32)]) -> Option<String> {
    if chunks.is_empty() {
        return None;
    }
    let mut reply = format!("Chunks with {tic} Ticket");
    for chunk in chunks {
        reply.push('\n');
        reply.push_str(&chunk_line(*chunk));
    }
    Some(reply)
}

/// Upstream's whole `byLocation` reply as one message: the header, then one
/// `<x>, <z>` line per matching chunk (header only when nothing matches,
/// exactly as `LoadedChunkData.java:125-139` prints for an unknown word).
pub fn location_reply(loc: &str, chunks: &[(i32, i32)]) -> String {
    let mut reply = location_header(loc);
    for chunk in chunks {
        reply.push('\n');
        reply.push_str(&chunk_line(*chunk));
    }
    reply
}

/// The message upstream prints after a manual item clear.
pub fn removed_message(count: usize) -> String {
    format!("Removed {count} Entities")
}

/// The line `/cu e find` prints for one entity.
pub fn entity_found_message(id: u32, kind: &str, pos: [f64; 3], name: Option<&str>) -> String {
    let at = format!("{:.1} {:.1} {:.1}", pos[0], pos[1], pos[2]);
    match name {
        Some(name) => format!("{id} {kind} at {at} name \"{name}\""),
        None => format!("{id} {kind} at {at}"),
    }
}

/// The line `/cu e entityData` prints for one entity: its id, kind and NBT as
/// SNBT (the glue caps the text so a long compound still fits in chat).
pub fn entity_data_message(id: u32, kind: &str, snbt: &str) -> String {
    format!("{id} {kind} {snbt}")
}

/// What `/cu e entityData` and `/cu e find` print when nothing matched.
pub fn no_entities_message(filter: &str) -> String {
    format!("No entities matching {filter} found")
}

/// `text` cut to at most `max_chars` characters (a trailing `...` counts),
/// never splitting a character: a chat line stays usable for a long compound.
pub fn short(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(3);
    let mut out: String = text.chars().take(keep).collect();
    out.push_str("...");
    out
}

// ---- item-clear configuration (upstream `ServerConfig.java:30-39`) ----

/// The item-clear settings. Defaults are upstream 9.0.4's: disabled, a
/// 30-minute check, a 1000-item limit, warnings 20 and 5 seconds before the
/// clear, and the `ITEMCLEAR INCOMING!` title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub timer_minutes: u32,
    pub maximum: usize,
    /// Seconds remaining at each warning, ascending.
    pub warnings: Vec<u32>,
    pub title: bool,
    pub title_text: String,
    pub warning_text: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: false,
            timer_minutes: 30,
            maximum: 1000,
            warnings: vec![5, 20],
            title: true,
            title_text: "ITEMCLEAR INCOMING!".to_owned(),
            warning_text: "ITEMCLEAR IN % SECONDS".to_owned(),
        }
    }
}

/// Parse the port's `key = value` config. Bad values keep their defaults and
/// are reported; unknown keys are reported too.
pub fn parse_config(input: &str) -> (Config, Vec<String>) {
    let mut config = Config::default();
    let mut warnings = Vec::new();
    for raw in input.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            warnings.push(format!("ignored line: {line}"));
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "enabled" => match parse_bool(value) {
                Some(parsed) => config.enabled = parsed,
                None => warnings.push(format!("enabled: not a boolean: {value}")),
            },
            "timer" => match value.parse::<u32>() {
                Ok(parsed) if parsed <= 1440 => config.timer_minutes = parsed,
                Ok(parsed) => {
                    config.timer_minutes = 1440;
                    warnings.push(format!("timer: clamped from {parsed}"));
                }
                Err(_) => warnings.push(format!("timer: not a number: {value}")),
            },
            "maximum" => match value.parse::<usize>() {
                Ok(parsed) => config.maximum = parsed,
                Err(_) => warnings.push(format!("maximum: not a number: {value}")),
            },
            "warnings" => {
                let text = strip_quotes(value).unwrap_or(value);
                let (parsed, problems) = parse_warnings(text);
                config.warnings = parsed;
                warnings.extend(problems);
            }
            "title" => match parse_bool(value) {
                Some(parsed) => config.title = parsed,
                None => warnings.push(format!("title: not a boolean: {value}")),
            },
            "titletext" => match strip_quotes(value) {
                Some(parsed) => config.title_text = parsed.to_owned(),
                None => warnings.push(format!("titletext: not a string: {value}")),
            },
            "warningtext" => match strip_quotes(value) {
                Some(parsed) => config.warning_text = parsed.to_owned(),
                None => warnings.push(format!("warningtext: not a string: {value}")),
            },
            _ => warnings.push(format!("unknown key: {key}")),
        }
    }
    (config, warnings)
}

/// Write the config back, with the upstream defaults as comments.
pub fn to_toml(config: &Config) -> String {
    let warnings = config
        .warnings
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let mut out = String::new();
    out.push_str("# Crash Utilities — item clear (MIT port of 9.0.4)\n");
    out.push_str("# enabled=false is upstream's default; set it to true to allow clears.\n");
    out.push_str(&format!("enabled = {}\n", config.enabled));
    out.push_str("# Minutes between the background checks (0 = every 10 seconds).\n");
    out.push_str(&format!("timer = {}\n", config.timer_minutes));
    out.push_str("# A clear starts when the level holds at least this many items.\n");
    out.push_str(&format!("maximum = {}\n", config.maximum));
    out.push_str("# Seconds remaining at each chat warning, comma separated.\n");
    out.push_str(&format!("warnings = \"{warnings}\"\n"));
    out.push_str("# Show the countdown title when a clear starts.\n");
    out.push_str(&format!("title = {}\n", config.title));
    out.push_str(&format!("titletext = \"{}\"\n", config.title_text));
    out.push_str("# The first % is replaced by the seconds remaining.\n");
    out.push_str(&format!("warningtext = \"{}\"\n", config.warning_text));
    out
}

/// Parse the `warnings` list: seconds remaining, ascending and deduplicated.
/// An empty or unusable list falls back to upstream's `5,20`.
pub fn parse_warnings(input: &str) -> (Vec<u32>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut problems = Vec::new();
    for part in input.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.parse::<u32>() {
            Ok(seconds) => warnings.push(seconds),
            Err(_) => problems.push(format!("warnings: not a number: {part}")),
        }
    }
    warnings.sort_unstable();
    warnings.dedup();
    if warnings.is_empty() {
        problems.push("warnings: empty, using 5,20".to_owned());
        warnings = vec![5, 20];
    }
    (warnings, problems)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn strip_quotes(value: &str) -> Option<&str> {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
}

// ---- the countdown (upstream `ClearItemTask.java:71-106`) ----

/// Minecraft's fixed tick rate: the countdown is measured in server ticks.
pub const TICKS_PER_SECOND: u64 = 20;

/// One chat warning: fire at `due_tick`, saying `seconds` remain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledWarning {
    pub due_tick: u64,
    pub seconds: u32,
}

/// The warning/clear schedule for a list of ascending warning seconds. The
/// last warning is the clear deadline (upstream `ClearItemTask.java:72`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearSchedule {
    pub total_ticks: u64,
    pub warnings: Vec<ScheduledWarning>,
}

pub fn clear_schedule(warnings: &[u32]) -> Option<ClearSchedule> {
    let last = *warnings.last()?;
    let total_ticks = u64::from(last) * TICKS_PER_SECOND;
    let mut warnings: Vec<ScheduledWarning> = warnings
        .iter()
        .map(|&seconds| ScheduledWarning {
            due_tick: u64::from(last.saturating_sub(seconds)) * TICKS_PER_SECOND,
            seconds,
        })
        .collect();
    warnings.sort_by_key(|warning| warning.due_tick);
    Some(ClearSchedule {
        total_ticks,
        warnings,
    })
}

/// Ticks between background checks: `timer` minutes, with upstream's
/// `timer = 0` meaning ten seconds (`ClearItemTask.java:51-54`).
pub fn period_ticks(minutes: u32) -> u64 {
    if minutes == 0 {
        10 * TICKS_PER_SECOND
    } else {
        u64::from(minutes) * 60 * TICKS_PER_SECOND
    }
}

// ---- messages ----

pub fn disabled_message() -> &'static str {
    "ItemClears are not enabled in the config"
}

pub fn count_message(count: usize, maximum: usize) -> String {
    format!("{count} Item Entities in World. Limit is set to {maximum}")
}

pub fn warning_message(template: &str, seconds: u32) -> String {
    template.replacen('%', &seconds.to_string(), 1)
}

pub fn cleared_message(count: usize) -> String {
    format!("{count} Items cleared")
}

pub fn prevented_message(count: usize) -> String {
    format!("Item Clear prevented. Only {count} items on the ground")
}

pub fn already_scheduled_message() -> &'static str {
    "Item clear already scheduled"
}

pub fn teleporting_message(name: &str, dimension: &str, pos: [i32; 3]) -> String {
    format!(
        "Teleporting {name} to {dimension} {} {} {}",
        pos[0], pos[1], pos[2]
    )
}

pub fn teleported_message(name: &str, dimension: &str, pos: [i32; 3]) -> String {
    format!(
        "Teleported {name} to {dimension} {} {} {}",
        pos[0], pos[1], pos[2]
    )
}

pub fn teleport_failed_message(name: &str) -> String {
    format!("Unable to teleport {name}")
}

/// Upstream's `tp <player> <otherPlayer>` success line
/// (`TeleportCommand.java:113`, `BlockPos.toString()` shape).
pub fn teleported_to_message(name: &str, pos: [i32; 3]) -> String {
    format!("Teleported {name} to {}, {}, {}", pos[0], pos[1], pos[2])
}

/// Upstream's failure when the teleport TARGET cannot be loaded
/// (`TeleportCommand.java:98`).
pub fn unable_read_source_message() -> &'static str {
    "Unable to read source player data"
}

/// Upstream's failure when the OTHER player cannot be loaded
/// (`TeleportCommand.java:77`).
pub fn unable_load_target_message() -> &'static str {
    "Unable to load target players data"
}

/// Upstream's failure when a named unstuck target cannot be loaded
/// (`UnstuckCommand.java:50-52`).
pub fn unable_load_playerdata_message(name: &str) -> String {
    format!("Unable to load playerdata for {name}")
}

pub fn unknown_dimension_message(word: &str) -> String {
    format!("Unknown dimension {word}")
}

pub fn unstuck_message(name: &str, pos: [i32; 3]) -> String {
    format!(
        "Sent Player {name} to a safe spot at {} {} {}",
        pos[0], pos[1], pos[2]
    )
}

/// The world-spawn landing for a block position: the block centred in its
/// column with the player's feet on the spawn's own y (the same centring the
/// safe-spot teleport used). `LevelRef::respawn_data` is the source.
pub fn spawn_destination(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]),
        f64::from(pos[2]) + 0.5,
    ]
}

/// Upstream's spawn-unstuck report (`UnstuckCommand`: `Sent Player <name> to Spawn`).
pub fn spawned_message(name: &str) -> String {
    format!("Sent Player {name} to Spawn")
}

pub fn no_safe_spot_message(name: &str) -> String {
    format!("No safe spot found for {name}")
}

pub fn unsticking_message(name: &str) -> String {
    format!("Unsticking {name}")
}

/// The playable range of the pin's three dimensions: `(min_y, max_y)` with an
/// exclusive top. The Nether's bedrock ceiling (y=127) is outside the logical
/// height, so a safe spot is never placed on top of it
/// (`LevelShape::OVERWORLD`/`NETHER`/`END`).
pub fn dimension_bounds(dimension: &str) -> (i32, i32) {
    match dimension {
        "minecraft:the_nether" => (0, 128),
        "minecraft:the_end" => (0, 256),
        _ => (-64, 320),
    }
}

/// The vanilla title command upstream runs when the countdown starts
/// (`ClearItemTask.java:109-115`).
pub fn title_command(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("title @a title {{\"text\":\"{escaped}\",\"color\":\"dark_red\"}}")
}

// ---- unstuck: the safe-spot rule ----

/// One sampled block of a column. `passable` is true for air and blocks that
/// do not collide and hold no fluid; `solid` is a full-collision floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnBlock {
    pub y: i32,
    pub solid: bool,
    pub passable: bool,
}

/// The highest standing place in `column`: feet and head passable with a solid
/// block directly below. Samples must be contiguous in y; a gap (an unloaded
/// chunk) is not a safe spot.
pub fn safe_spot(column: &[ColumnBlock]) -> Option<i32> {
    let mut blocks = column.to_vec();
    blocks.sort_by_key(|block| std::cmp::Reverse(block.y));
    for window in blocks.windows(3) {
        let [head, feet, floor] = window else {
            continue;
        };
        if head.y == feet.y + 1
            && feet.y == floor.y + 1
            && head.passable
            && feet.passable
            && floor.solid
        {
            return Some(feet.y);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_roots_and_entity_aliases_are_accepted() {
        for root in ROOTS {
            for entities in ["e", "entities", "entity"] {
                assert_eq!(
                    parse(&format!("{root} {entities} remove items")),
                    Action::RemoveItems
                );
            }
            assert_eq!(parse(&format!("{root} help")), Action::Help);
        }
    }

    #[test]
    fn unrelated_commands_are_not_claimed() {
        for line in [
            "",
            "cu",
            "cu e",
            "cu e remove",
            "cu remove items",
            "cu e remove blocks",
            "time set noon",
            "cup e remove items",
        ] {
            // `cu e remove blocks` is a kind filter now (a valid word that
            // matches no entity), so it is claimed; keep it out below.
            if line == "cu e remove blocks" {
                assert_eq!(
                    parse(line),
                    Action::RemoveEntities { filter: "blocks" },
                    "{line}"
                );
                continue;
            }
            assert_eq!(parse(line), Action::Unknown, "{line}");
        }
    }

    #[test]
    fn extra_arguments_are_not_part_of_the_slice() {
        // Upstream's `items [force] [name]` quirks are not implemented; do not
        // claim lines we would silently misinterpret.
        assert_eq!(parse("cu e remove items force"), Action::Unknown);
        assert_eq!(parse("cu e remove items x Stone"), Action::Unknown);
        assert_eq!(parse("cu help extra"), Action::Unknown);
    }

    #[test]
    fn entity_commands_parse_a_kind_a_group_or_a_name() {
        for (line, expected) in [
            (
                "cu e remove zombie",
                Action::RemoveEntities { filter: "zombie" },
            ),
            (
                "crashutilities entities remove minecraft:zombie",
                Action::RemoveEntities {
                    filter: "minecraft:zombie",
                },
            ),
            (
                "cu entity remove hostile",
                Action::RemoveEntities { filter: "hostile" },
            ),
            (
                "cu e entityData sheep",
                Action::EntityData { filter: "sheep" },
            ),
            (
                "cu e entitydata minecraft:sheep",
                Action::EntityData {
                    filter: "minecraft:sheep",
                },
            ),
            (
                "cu e find Flossy",
                Action::FindEntities { needle: "Flossy" },
            ),
        ] {
            assert_eq!(parse(line), expected, "{line}");
        }
        // A kind word that cannot be an id, or no word at all: the command is
        // recognised, the argument is not.
        for line in [
            "cu e remove Zombie",
            "cu e remove zombie!",
            "cu e entityData Sheep",
            "cu e find tw$o",
        ] {
            assert_eq!(parse(line), Action::Usage(ENTITY_USAGE), "{line}");
        }
        // Incomplete or extra words stay unclaimed, as before.
        for line in [
            "cu e remove",
            "cu e entityData",
            "cu e find",
            "cu e find two words",
            "cu e remove items force",
        ] {
            assert_eq!(parse(line), Action::Unknown, "{line}");
        }
        // `remove items` keeps its own action.
        assert_eq!(parse("cu e remove items"), Action::RemoveItems);
    }

    #[test]
    fn entity_kind_matching_ignores_the_vanilla_namespace() {
        assert!(kind_matches("minecraft:sheep", "sheep"));
        assert!(kind_matches("sheep", "minecraft:sheep"));
        assert!(kind_matches("minecraft:sheep", "minecraft:sheep"));
        assert!(!kind_matches("minecraft:sheep", "cow"));
        assert!(!kind_matches("minecraft:sheep", "shee"));
    }

    #[test]
    fn entity_messages_name_the_entity() {
        assert_eq!(
            entity_found_message(42, "minecraft:sheep", [1.5, 64.0, -2.5], Some("Flossy")),
            "42 minecraft:sheep at 1.5 64.0 -2.5 name \"Flossy\""
        );
        assert_eq!(
            entity_found_message(7, "minecraft:pig", [0.0, 70.0, 0.0], None),
            "7 minecraft:pig at 0.0 70.0 0.0"
        );
        assert_eq!(
            entity_data_message(42, "minecraft:sheep", "{CustomName:\"Flossy\"}"),
            "42 minecraft:sheep {CustomName:\"Flossy\"}"
        );
        assert_eq!(
            no_entities_message("sheep"),
            "No entities matching sheep found"
        );
        assert_eq!(short("short", 10), "short");
        assert_eq!(short("abcdefghij", 10), "abcdefghij");
        assert_eq!(short("abcdefghijk", 10), "abcdefg...");
        // Characters, not bytes: a multi-byte name is never split.
        assert_eq!(short("αααααα", 5), "αα...");
    }

    #[test]
    fn the_message_matches_upstream_and_counts() {
        assert_eq!(removed_message(0), "Removed 0 Entities");
        assert_eq!(removed_message(5), "Removed 5 Entities");
    }

    #[test]
    fn call_item_clear_accepts_the_upstream_and_tree_spellings() {
        for root in ROOTS {
            assert_eq!(
                parse(&format!("{root} callItemClear")),
                Action::CallItemClear
            );
            assert_eq!(
                parse(&format!("{root} callitemclear")),
                Action::CallItemClear
            );
            assert_eq!(parse(&format!("{root} unstuck")), Action::Unstuck);
        }
    }

    #[test]
    fn tp_parses_a_dimension_and_a_block_position() {
        assert_eq!(
            parse("cu tp the_nether 0 70 0"),
            Action::Teleport {
                dimension: "minecraft:the_nether",
                pos: [0, 70, 0]
            }
        );
        assert_eq!(
            parse("crashutilities tp minecraft:the_end -3 64 12"),
            Action::Teleport {
                dimension: "minecraft:the_end",
                pos: [-3, 64, 12]
            }
        );
        assert_eq!(
            parse("cu tp overworld 1 2 3"),
            Action::Teleport {
                dimension: "minecraft:overworld",
                pos: [1, 2, 3]
            }
        );
    }

    #[test]
    fn tp_reports_an_unknown_dimension() {
        // A namespaced word cannot be a player name, so it stays the
        // dimension refusal. A BARE unknown word parses as the named-player
        // candidate (see tp_named_parses...): the tick-time lookup decides
        // between the online player, the offline refusal and this same line.
        assert_eq!(
            parse("cu tp minecraft:nowhere 0 70 0"),
            Action::BadDimension("minecraft:nowhere")
        );
        assert_eq!(
            parse("cu tp Alex 0 70 0 minecraft:nowhere"),
            Action::BadDimension("minecraft:nowhere")
        );
    }

    #[test]
    fn tp_named_parses_the_player_forms() {
        // Upstream tree (`TeleportCommand.java:23-33`): `tp <player> <pos>
        // [dim]` and `tp <player> <otherPlayer>`. A known dimension word in
        // first position keeps the published self form (existing test above).
        assert_eq!(
            parse("cu tp Alex 0 70 0"),
            Action::TeleportNamed {
                name: "Alex",
                dimension: None,
                pos: [0, 70, 0],
            }
        );
        assert_eq!(
            parse("crashutilities tp Alex -3 64 12 the_end"),
            Action::TeleportNamed {
                name: "Alex",
                dimension: Some("minecraft:the_end"),
                pos: [-3, 64, 12],
            }
        );
        assert_eq!(
            parse("cu tp Alex Steve"),
            Action::TeleportNear {
                name: "Alex",
                other: "Steve",
            }
        );
        assert_eq!(
            parse("cu tp nowhere 0 70 0"),
            Action::TeleportNamed {
                name: "nowhere",
                dimension: None,
                pos: [0, 70, 0],
            }
        );
    }

    #[test]
    fn tp_named_rejects_bad_arguments() {
        for line in [
            "cu tp Alex",
            "cu tp Alex 0 70",
            "cu tp Alex x 70 0",
            "cu tp Alex 0 70 0.5",
            "cu tp Alex 40000000 70 0",
            "cu tp Alex Steve extra",
        ] {
            assert!(matches!(parse(line), Action::Usage(TP_USAGE)), "{line}");
        }
        assert_eq!(
            parse("cu tp minecraft:Alex 0 70 0"),
            Action::BadDimension("minecraft:Alex")
        );
    }

    #[test]
    fn unstuck_named_parses() {
        assert_eq!(
            parse("cu unstuck Alex"),
            Action::UnstuckNamed { name: "Alex" }
        );
        assert_eq!(
            parse("crashutilities unstuck Alex"),
            Action::UnstuckNamed { name: "Alex" }
        );
        assert_eq!(parse("cu unstuck"), Action::Unstuck);
    }

    #[test]
    fn named_teleport_and_unstuck_lines_are_upstream_exact() {
        assert_eq!(
            teleported_to_message("Alex", [3, 64, -2]),
            "Teleported Alex to 3, 64, -2"
        );
        assert_eq!(
            unable_read_source_message(),
            "Unable to read source player data"
        );
        assert_eq!(
            unable_load_target_message(),
            "Unable to load target players data"
        );
        assert_eq!(
            unable_load_playerdata_message("Alex"),
            "Unable to load playerdata for Alex"
        );
        assert!(HELP.iter().any(|line| line.contains("/cu tp <name>")));
        assert!(HELP.iter().any(|line| line.contains("/cu unstuck <name>")));
    }

    #[test]
    fn tp_rejects_bad_arguments() {
        for line in [
            "cu tp",
            "cu tp the_nether",
            "cu tp the_nether 0 70",
            "cu tp the_nether x 70 0",
            "cu tp the_nether 0 70 0.5",
            "cu tp the_nether 40000000 70 0",
        ] {
            assert_eq!(parse(line), Action::Usage(TP_USAGE), "{line}");
        }
    }

    #[test]
    fn config_defaults_match_upstream_9_0_4() {
        let config = Config::default();
        assert!(!config.enabled);
        assert_eq!(config.timer_minutes, 30);
        assert_eq!(config.maximum, 1000);
        assert_eq!(config.warnings, vec![5, 20]);
        assert!(config.title);
        assert_eq!(config.title_text, "ITEMCLEAR INCOMING!");
        assert_eq!(config.warning_text, "ITEMCLEAR IN % SECONDS");
    }

    #[test]
    fn config_parses_and_round_trips() {
        let (config, warnings) = parse_config(
            "enabled = true\ntimer = 5\nmaximum = 12\nwarnings = \"20,5\"\ntitle = false\ntitletext = \"CLEAR\"\nwarningtext = \"% LEFT\"\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(config.enabled);
        assert_eq!(config.timer_minutes, 5);
        assert_eq!(config.maximum, 12);
        assert_eq!(config.warnings, vec![5, 20]);
        assert!(!config.title);
        assert_eq!(config.title_text, "CLEAR");
        assert_eq!(config.warning_text, "% LEFT");
        let (again, warnings) = parse_config(&to_toml(&config));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(again, config);
    }

    #[test]
    fn bad_config_values_keep_defaults_and_warn() {
        let (config, warnings) =
            parse_config("enabled = maybe\nmaximum = -1\nwarnings = \"x,5\"\n");
        assert!(!config.enabled);
        assert_eq!(config.maximum, 1000);
        assert_eq!(config.warnings, vec![5]);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }

    #[test]
    fn warnings_sort_and_deduplicate() {
        let (warnings, problems) = parse_warnings("20, 5, 5, 12");
        assert_eq!(warnings, vec![5, 12, 20]);
        assert!(problems.is_empty());
        let (warnings, problems) = parse_warnings("");
        assert_eq!(warnings, vec![5, 20]);
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn the_clear_schedule_fires_warnings_then_clears() {
        let schedule = clear_schedule(&[5, 20]).expect("a schedule");
        assert_eq!(schedule.total_ticks, 400);
        assert_eq!(
            schedule.warnings,
            vec![
                ScheduledWarning {
                    due_tick: 0,
                    seconds: 20
                },
                ScheduledWarning {
                    due_tick: 300,
                    seconds: 5
                },
            ]
        );
        assert_eq!(clear_schedule(&[]), None);
    }

    #[test]
    fn messages_match_upstream_9_0_4() {
        assert_eq!(
            disabled_message(),
            "ItemClears are not enabled in the config"
        );
        assert_eq!(
            count_message(5, 1000),
            "5 Item Entities in World. Limit is set to 1000"
        );
        assert_eq!(
            warning_message("ITEMCLEAR IN % SECONDS", 20),
            "ITEMCLEAR IN 20 SECONDS"
        );
        assert_eq!(cleared_message(5), "5 Items cleared");
        assert_eq!(
            prevented_message(2),
            "Item Clear prevented. Only 2 items on the ground"
        );
        assert_eq!(
            teleported_message("Alex", "minecraft:the_nether", [0, 70, 0]),
            "Teleported Alex to minecraft:the_nether 0 70 0"
        );
        assert_eq!(
            unknown_dimension_message("nowhere"),
            "Unknown dimension nowhere"
        );
        assert_eq!(
            unstuck_message("Alex", [0, 64, 0]),
            "Sent Player Alex to a safe spot at 0 64 0"
        );
        assert_eq!(unsticking_message("Alex"), "Unsticking Alex");
    }

    #[test]
    fn spawn_unstuck_lines_are_upstream_exact() {
        assert_eq!(spawned_message("Alex"), "Sent Player Alex to Spawn");
    }

    #[test]
    fn spawn_destination_centres_the_spawn_block() {
        assert_eq!(spawn_destination([20, 70, 20]), [20.5, 70.0, 20.5]);
        assert_eq!(spawn_destination([-3, 64, 5]), [-2.5, 64.0, 5.5]);
    }

    #[test]
    fn dimension_bounds_match_the_pins_level_shapes() {
        assert_eq!(dimension_bounds("minecraft:overworld"), (-64, 320));
        assert_eq!(dimension_bounds("minecraft:the_nether"), (0, 128));
        assert_eq!(dimension_bounds("minecraft:the_end"), (0, 256));
    }

    #[test]
    fn safe_spot_picks_the_highest_standing_place() {
        let mut column = Vec::new();
        for y in -64..=100 {
            let solid = y <= 63 || (70..=71).contains(&y);
            column.push(ColumnBlock {
                y,
                solid,
                passable: !solid,
            });
        }
        assert_eq!(safe_spot(&column), Some(72));
    }

    #[test]
    fn safe_spot_rejects_fluid_and_missing_floor() {
        let lava = vec![
            ColumnBlock {
                y: 62,
                solid: false,
                passable: false,
            },
            ColumnBlock {
                y: 63,
                solid: true,
                passable: false,
            },
            ColumnBlock {
                y: 64,
                solid: false,
                passable: false,
            },
            ColumnBlock {
                y: 65,
                solid: false,
                passable: true,
            },
            ColumnBlock {
                y: 66,
                solid: false,
                passable: true,
            },
        ];
        assert_eq!(safe_spot(&lava), None);
        let void = vec![
            ColumnBlock {
                y: 63,
                solid: false,
                passable: true,
            },
            ColumnBlock {
                y: 64,
                solid: false,
                passable: true,
            },
            ColumnBlock {
                y: 65,
                solid: false,
                passable: true,
            },
        ];
        assert_eq!(safe_spot(&void), None);
    }

    #[test]
    fn the_periodic_check_matches_upstream() {
        assert_eq!(period_ticks(0), 200);
        assert_eq!(period_ticks(30), 36_000);
    }

    #[test]
    fn the_title_command_escapes_its_text() {
        assert_eq!(
            title_command("ITEMCLEAR INCOMING!"),
            "title @a title {\"text\":\"ITEMCLEAR INCOMING!\",\"color\":\"dark_red\"}"
        );
        assert_eq!(
            title_command("say \"hi\"\\"),
            "title @a title {\"text\":\"say \\\"hi\\\"\\\\\",\"color\":\"dark_red\"}"
        );
    }

    #[test]
    fn chunks_bylocation_parses_both_spellings_and_roots() {
        assert_eq!(parse("cu chunks bylocation"), Action::ChunksByLocation);
        assert_eq!(parse("cu chunks byLocation"), Action::ChunksByLocation);
        assert_eq!(
            parse("crashutilities chunks bylocation"),
            Action::ChunksByLocation
        );
        assert_eq!(parse("cu chunks byticket"), Action::Usage(CHUNKS_USAGE));
        assert_eq!(parse("cu chunks"), Action::Usage(CHUNKS_USAGE));
    }

    #[test]
    fn chunks_bylocation_word_parses_and_filters_by_status() {
        assert_eq!(
            parse("cu chunks bylocation FULL"),
            Action::ChunksByLocationWord { loc: "FULL" }
        );
        assert_eq!(
            parse("cu chunks byLocation ENTITY_TICKING"),
            Action::ChunksByLocationWord {
                loc: "ENTITY_TICKING"
            }
        );
        assert_eq!(
            parse("crashutilities chunks bylocation PRIMED"),
            Action::ChunksByLocationWord { loc: "PRIMED" }
        );
        // The filter keeps only exact (case-sensitive) word matches, in the
        // caller's order; other statuses are excluded.
        let chunks: &[((i32, i32), &str)] = &[
            ((0, 0), "ENTITY_TICKING"),
            ((1, 0), "FULL"),
            ((0, 1), "ENTITY_TICKING"),
            ((-2, 3), "BLOCK_TICKING"),
        ];
        assert_eq!(
            chunks_with_location(chunks, "ENTITY_TICKING"),
            vec![(0, 0), (0, 1)]
        );
        assert_eq!(chunks_with_location(chunks, "FULL"), vec![(1, 0)]);
        assert!(chunks_with_location(chunks, "INACCESSIBLE").is_empty());
        assert!(chunks_with_location(chunks, "full").is_empty());
        assert!(chunks_with_location(&[], "FULL").is_empty());
    }

    #[test]
    fn chunks_location_reply_is_header_exact_and_header_only_when_empty() {
        assert_eq!(
            location_reply("ENTITY_TICKING", &[(0, 0), (0, 1)]),
            "Chunks with LocationType ENTITY_TICKING\n0, 0\n0, 1"
        );
        assert_eq!(
            location_reply("BOGUS", &[]),
            "Chunks with LocationType BOGUS"
        );
        assert_eq!(location_header("PRIMED"), "Chunks with LocationType PRIMED");
    }

    #[test]
    fn chunks_byticket_parses_and_maps_kinds() {
        assert_eq!(
            parse("cu chunks byticket player"),
            Action::ChunksByTicket { tic: "player" }
        );
        assert_eq!(
            parse("cu chunks byTicket portal"),
            Action::ChunksByTicket { tic: "portal" }
        );
        assert_eq!(
            parse("crashutilities chunks byticket no_ticket"),
            Action::ChunksByTicket { tic: "no_ticket" }
        );
        assert_eq!(parse("cu chunks byticket"), Action::Usage(CHUNKS_USAGE));
        // Measured mapping table (gate log): pin kinds -> upstream words.
        assert_eq!(ticket_word("player_simulation"), Some("player"));
        assert_eq!(ticket_word("portal"), Some("portal"));
        assert_eq!(ticket_word("dragon"), Some("dragon"));
        assert_eq!(ticket_word("forced"), Some("forced"));
        assert_eq!(ticket_word("some_mod:custom"), Some("some_mod:custom"));
        assert_eq!(ticket_word("player_loading"), None);
        assert_eq!(ticket_word("viewed"), None);
    }

    #[test]
    fn chunks_with_ticket_filters_and_no_ticket_is_the_empty_bucket() {
        // (chunk, upstream words from ticket_word over the chunk's kinds)
        let chunks: &[((i32, i32), &[&str])] = &[
            ((0, 0), &["player"]),
            ((1, 0), &[]),
            ((0, 1), &["portal", "player"]),
            ((5, 5), &["some_mod:custom"]),
        ];
        assert_eq!(chunks_with_ticket(chunks, "player"), vec![(0, 0), (0, 1)]);
        assert_eq!(chunks_with_ticket(chunks, "portal"), vec![(0, 1)]);
        assert_eq!(chunks_with_ticket(chunks, "no_ticket"), vec![(1, 0)]);
        assert!(chunks_with_ticket(chunks, "qqnonsense").is_empty());
        assert!(chunks_with_ticket(chunks, "Player").is_empty());
    }

    #[test]
    fn ticket_reply_is_silent_when_nothing_matches() {
        assert_eq!(
            ticket_reply("player", &[(0, 0)]),
            Some("Chunks with player Ticket\n0, 0".to_owned())
        );
        assert_eq!(ticket_reply("qqnonsense", &[]), None);
        assert_eq!(ticket_reply("player", &[]), None);
    }

    #[test]
    fn chunks_dim_scope_parses_all_three_forms() {
        assert_eq!(
            parse("cu chunks the_nether bylocation"),
            Action::ChunksByLocationIn {
                dimension: "minecraft:the_nether"
            }
        );
        assert_eq!(
            parse("cu chunks minecraft:the_end bylocation ENTITY_TICKING"),
            Action::ChunksByLocationWordIn {
                dimension: "minecraft:the_end",
                loc: "ENTITY_TICKING"
            }
        );
        assert_eq!(
            parse("crashutilities chunks overworld byticket player"),
            Action::ChunksByTicketIn {
                dimension: "minecraft:overworld",
                tic: "player"
            }
        );
        // The dim word is accepted bare or minecraft:-prefixed (tp precedent).
        assert_eq!(
            parse("cu chunks minecraft:the_nether byLocation"),
            Action::ChunksByLocationIn {
                dimension: "minecraft:the_nether"
            }
        );
    }

    #[test]
    fn chunks_unknown_dim_scope_refuses_like_tp() {
        assert_eq!(
            parse("cu chunks nowhere bylocation"),
            Action::BadDimension("nowhere")
        );
        assert_eq!(
            parse("cu chunks nowhere byticket player"),
            Action::BadDimension("nowhere")
        );
        assert_eq!(
            unknown_dimension_message("nowhere"),
            "Unknown dimension nowhere"
        );
        // A bare dim word alone is the (blocked) plain form: usage, no action.
        assert_eq!(parse("cu chunks the_nether"), Action::Usage(CHUNKS_USAGE));
        assert_eq!(
            parse("cu chunks the_nether bylocation FULL extra"),
            Action::Usage(CHUNKS_USAGE)
        );
    }

    #[test]
    fn chunks_all_levels_forms_parse() {
        assert_eq!(
            parse("cu chunks all bylocation"),
            Action::ChunksByLocationAll
        );
        assert_eq!(
            parse("cu chunks all byLocation ENTITY_TICKING"),
            Action::ChunksByLocationWordAll {
                loc: "ENTITY_TICKING"
            }
        );
        assert_eq!(
            parse("crashutilities chunks all byticket player"),
            Action::ChunksByTicketAll { tic: "player" }
        );
        assert_eq!(parse("cu chunks all"), Action::Usage(CHUNKS_USAGE));
        assert_eq!(parse("cu chunks all byticket"), Action::Usage(CHUNKS_USAGE));
    }

    #[test]
    fn level_sections_attribute_each_level_without_conflation() {
        // The same coordinate staged in two levels appears in BOTH sections.
        let sections: &[(&str, Option<&str>)] = &[
            ("minecraft:overworld", None),
            (
                "minecraft:the_nether",
                Some("Chunks with player Ticket\n0, 0"),
            ),
            ("minecraft:the_end", Some("Chunks with player Ticket\n0, 0")),
        ];
        assert_eq!(
            level_sections(sections),
            "[minecraft:overworld]\n[minecraft:the_nether]\nChunks with \
             player Ticket\n0, 0\n[minecraft:the_end]\nChunks with player \
             Ticket\n0, 0"
        );
        assert_eq!(level_sections(&[]), "");
    }

    #[test]
    fn blockentity_forms_parse() {
        assert_eq!(parse("cu blockentity entitydata"), Action::BlockEntityData);
        assert_eq!(parse("cu blockentity entityData"), Action::BlockEntityData);
        assert_eq!(
            parse("cu blockentity find chest"),
            Action::BlockEntityFind { res: "chest" }
        );
        assert_eq!(
            parse("cu blockentity find minecraft:furnace"),
            Action::BlockEntityFind {
                res: "minecraft:furnace"
            }
        );
        assert_eq!(
            parse("cu blockentity delete 10 64 -3"),
            Action::BlockEntityDelete { pos: [10, 64, -3] }
        );
        assert_eq!(
            parse("cu blockentity find"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
        assert_eq!(
            parse("cu blockentity delete 1 2"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
        assert_eq!(
            parse("cu blockentity delete 1 x 3"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
        assert_eq!(
            parse("cu blockentity delete 30000001 64 0"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
        assert_eq!(
            parse("cu blockentity bogus"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
    }

    #[test]
    fn block_entity_chunk_box_and_census_are_exact() {
        assert_eq!(chunk_box([0, 0], -64, 384), ([0, -64, 0], [16, 320, 16]));
        assert_eq!(chunk_box([-1, 2], 0, 128), ([-16, 0, 32], [0, 128, 48]));
        let bes: &[([i32; 3], &str)] = &[
            ([0, 64, 0], "minecraft:chest"),
            ([1, 64, 0], "minecraft:furnace"),
            ([2, 64, 0], "minecraft:chest"),
        ];
        assert_eq!(
            be_census(bes),
            vec![
                ("minecraft:furnace".to_owned(), 1),
                ("minecraft:chest".to_owned(), 2),
            ]
        );
        assert_eq!(
            be_census_reply(&be_census(bes)),
            Some("minecraft:furnace Count 1\nminecraft:chest Count 2".to_owned())
        );
        assert_eq!(be_census_reply(&[]), None);
    }

    #[test]
    fn block_entity_find_reply_filters_and_formats() {
        let bes: &[([i32; 3], &str)] = &[
            ([0, 64, 0], "minecraft:chest"),
            ([1, 64, 0], "minecraft:furnace"),
            ([2, 64, 0], "minecraft:chest"),
        ];
        assert_eq!(
            be_find_reply(bes, "chest"),
            Some(" - [0,64,0]\n - [2,64,0]".to_owned())
        );
        assert_eq!(
            be_find_reply(bes, "minecraft:furnace"),
            Some(" - [1,64,0]".to_owned())
        );
        assert_eq!(be_find_reply(bes, "sign"), None);
    }

    #[test]
    fn blockentity_dim_scoped_forms_parse() {
        assert_eq!(
            parse("cu blockentity the_nether entitydata"),
            Action::BlockEntityDataIn {
                dimension: "minecraft:the_nether"
            }
        );
        assert_eq!(
            parse("cu blockentity minecraft:the_end find chest"),
            Action::BlockEntityFindIn {
                dimension: "minecraft:the_end",
                res: "chest"
            }
        );
        assert_eq!(
            parse("cu blockentity nowhere entitydata"),
            Action::BadDimension("nowhere")
        );
        assert_eq!(
            parse("cu blockentity nowhere find chest"),
            Action::BadDimension("nowhere")
        );
        assert_eq!(
            parse("cu blockentity the_nether find"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
        assert_eq!(
            parse("cu blockentity the_nether entitydata extra"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
        // Delete has no dim form upstream: a dim word there is a usage error.
        assert_eq!(
            parse("cu blockentity the_nether delete 1 64 1"),
            Action::Usage(BLOCKENTITY_USAGE)
        );
    }

    #[test]
    fn a_loaded_chunk_is_tracked_once_and_pruned_on_unload() {
        let mut table = ChunkTable::new();
        table.mark_loaded("minecraft:the_end", [0, 0]);
        table.mark_loaded("minecraft:the_end", [0, 0]);
        table.mark_loaded("minecraft:the_end", [3, -2]);
        assert_eq!(table.loaded_count("minecraft:the_end"), 2);
        table.mark_unloaded("minecraft:the_end", [0, 0]);
        assert_eq!(table.loaded_count("minecraft:the_end"), 1);
        assert_eq!(
            table.nearest("minecraft:the_end", [0, 0], CHUNK_LIST_LIMIT),
            vec![(3, -2)]
        );
        // Unloading an absent chunk, or one of another dimension, is a no-op.
        table.mark_unloaded("minecraft:the_end", [0, 0]);
        table.mark_unloaded("minecraft:the_nether", [3, -2]);
        assert_eq!(table.loaded_count("minecraft:the_end"), 1);
    }

    #[test]
    fn forget_dimension_and_reset_clear_only_their_scope() {
        let mut table = ChunkTable::new();
        table.mark_loaded("minecraft:the_end", [1, 1]);
        table.mark_loaded("minecraft:the_nether", [1, 1]);
        table.forget_dimension("minecraft:the_end");
        assert_eq!(table.loaded_count("minecraft:the_end"), 0);
        assert_eq!(table.loaded_count("minecraft:the_nether"), 1);
        table.reset_all();
        assert_eq!(table.loaded_count("minecraft:the_nether"), 0);
    }

    #[test]
    fn nearest_puts_the_callers_chunk_first_then_by_distance() {
        let mut table = ChunkTable::new();
        for chunk in [[5, 5], [1, 0], [0, 0], [-1, 0], [0, 2], [100, 100]] {
            table.mark_loaded("minecraft:the_end", chunk);
        }
        // Distance squared from (0,0): (0,0)=0, then the ring at 1 ordered by
        // (x, z) tie-break, then (0,2)=4, (5,5)=50, (100,100)=20000.
        assert_eq!(
            table.nearest("minecraft:the_end", [0, 0], CHUNK_LIST_LIMIT),
            vec![(0, 0), (-1, 0), (1, 0), (0, 2), (5, 5), (100, 100)]
        );
        // The limit caps the nearest-first listing, never the caller's chunk.
        assert_eq!(
            table.nearest("minecraft:the_end", [0, 0], 3),
            vec![(0, 0), (-1, 0), (1, 0)]
        );
        // A dimension with no tracked chunks lists nothing.
        assert!(
            table
                .nearest("minecraft:overworld", [0, 0], CHUNK_LIST_LIMIT)
                .is_empty()
        );
    }

    #[test]
    fn block_positions_map_to_their_chunk_with_floor_division() {
        assert_eq!(chunk_of_block([0, 64, 0]), [0, 0]);
        assert_eq!(chunk_of_block([15, 64, 31]), [0, 1]);
        assert_eq!(chunk_of_block([16, 64, -1]), [1, -1]);
        assert_eq!(chunk_of_block([-1, 64, -17]), [-1, -2]);
    }

    #[test]
    fn chunk_reply_lines_are_exact() {
        assert_eq!(
            chunks_header("minecraft:the_end", 613, 64),
            "Chunks in minecraft:the_end: 613 loaded, showing nearest 64"
        );
        assert_eq!(
            chunks_header("minecraft:the_nether", 3, 3),
            "Chunks in minecraft:the_nether: 3 loaded, showing nearest 3"
        );
        assert_eq!(chunk_line((0, 0)), "0, 0");
        assert_eq!(chunk_line((-4, 17)), "-4, 17");
        assert_eq!(
            chunks_reply("minecraft:the_end", 841, &[(0, 0), (-1, 0)]),
            "Chunks in minecraft:the_end: 841 loaded, showing nearest 2\n0, 0\n-1, 0"
        );
        assert_eq!(
            CHUNKS_USAGE,
            "usage: /cu chunks bylocation [<loc>] | /cu chunks byticket <tic>"
        );
        assert!(
            HELP.iter()
                .any(|line| line.contains("/cu chunks bylocation"))
        );
    }

    #[test]
    fn inventory_commands_parse() {
        assert_eq!(
            parse("cu i read Steve"),
            Action::InventoryRead { name: "Steve" }
        );
        assert_eq!(
            parse("crashutilities inventory read Steve"),
            Action::InventoryRead { name: "Steve" }
        );
        assert_eq!(
            parse("cu i remove Steve 5"),
            Action::InventoryRemove {
                name: "Steve",
                slot_type: None,
                slot: 5
            }
        );
        assert_eq!(
            parse("cu i remove Steve armor 2"),
            Action::InventoryRemove {
                name: "Steve",
                slot_type: Some("armor"),
                slot: 2
            }
        );
        assert_eq!(
            parse("cu inventory remove Steve offhand 0"),
            Action::InventoryRemove {
                name: "Steve",
                slot_type: Some("offhand"),
                slot: 0
            }
        );
        assert_eq!(
            parse("cu i remove Steve -1"),
            Action::InventoryRemove {
                name: "Steve",
                slot_type: None,
                slot: -1
            }
        );
        assert_eq!(parse("cu i read"), Action::Usage(INVENTORY_USAGE));
        assert_eq!(parse("cu i remove Steve"), Action::Usage(INVENTORY_USAGE));
        assert_eq!(
            parse("cu i remove Steve bogus"),
            Action::Usage(INVENTORY_USAGE)
        );
        assert_eq!(
            parse("cu i open Steve"),
            Action::InventoryOpen { name: "Steve" }
        );
        assert_eq!(
            parse("cu inventory enderchest Steve"),
            Action::InventoryOpenEnder { name: "Steve" }
        );
        assert_eq!(parse("cu i open"), Action::Usage(INVENTORY_USAGE));
    }

    #[test]
    fn inventory_slot_numbers_map_upstream_lists_to_pin_numbers() {
        // `inventory` is the 36 main slots; no type defaults to it.
        assert_eq!(inventory_slot_number(None, 0), Some(0));
        assert_eq!(inventory_slot_number(Some("inventory"), 35), Some(35));
        assert_eq!(inventory_slot_number(Some("inventory"), 36), None);
        assert_eq!(inventory_slot_number(None, -1), None);
        // `armor` list 0..3 is feet..head = pin 36..39.
        assert_eq!(inventory_slot_number(Some("armor"), 0), Some(36));
        assert_eq!(inventory_slot_number(Some("armor"), 2), Some(38));
        assert_eq!(inventory_slot_number(Some("armor"), 3), Some(39));
        assert_eq!(inventory_slot_number(Some("armor"), 4), None);
        // `offhand` has the one slot 0 = pin 40.
        assert_eq!(inventory_slot_number(Some("offhand"), 0), Some(40));
        assert_eq!(inventory_slot_number(Some("offhand"), 1), None);
        assert_eq!(inventory_slot_number(Some("curios"), 0), None);
    }

    #[test]
    fn inventory_read_reply_sections_are_exact() {
        let entries = vec![
            (0u32, "minecraft:diamond".to_owned()),
            (38, "minecraft:iron_chestplate".to_owned()),
            (40, "minecraft:shield".to_owned()),
        ];
        assert_eq!(
            inventory_read_reply(&entries),
            "Offhand\n[0] minecraft:shield\nArmor\n[2] minecraft:iron_chestplate\nInventory\n[0] minecraft:diamond"
        );
        // Upstream prints every header even with nothing in the slots.
        assert_eq!(inventory_read_reply(&[]), "Offhand\nArmor\nInventory");
    }

    #[test]
    fn inventory_open_rules_are_upstream_exact() {
        assert_eq!(cannot_find_player_message(), "Cannot find Player");
        assert_eq!(cannot_load_player_message(), "Cannot load playerData");
        assert_eq!(
            open_player_only_message(),
            "You need to be a player to use this command, consider using \"cu inventory read\" instead"
        );
        // Menu index -> pin slot for the two container kinds (main 36, ender 27).
        assert_eq!(open_menu_rows(false), 4);
        assert_eq!(open_menu_rows(true), 3);
        assert_eq!(open_menu_slot_count(false), 36);
        assert_eq!(open_menu_slot_count(true), 27);
        // Sync diff: only changed indexes, in order, None = emptied.
        let before: Vec<Option<&str>> =
            vec![Some("minecraft:diamond"), None, Some("minecraft:stone")];
        let after: Vec<Option<&str>> =
            vec![None, Some("minecraft:shield"), Some("minecraft:stone")];
        assert_eq!(
            menu_sync_writes(&before, &after),
            vec![(0, None), (1, Some("minecraft:shield"))]
        );
        assert!(menu_sync_writes(&before, &before).is_empty());
        assert!(HELP.iter().any(|line| line.contains("/cu i open <name>")));
        assert!(
            HELP.iter()
                .any(|line| line.contains("/cu i enderchest <name>"))
        );
    }

    #[test]
    fn inventory_remove_messages_are_upstream_exact() {
        assert_eq!(
            inventory_removed_message("minecraft:diamond", "Steve"),
            "minecraft:diamond has been deleted from Steve's InventorySlot"
        );
        assert_eq!(
            inventory_remove_failed_message(5),
            "Failed to delete item from slot5, slot is empty?"
        );
        assert!(HELP.iter().any(|line| line.contains("/cu i read <name>")));
    }
}
