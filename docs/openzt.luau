--!strict
-- `@openzt`, API version 1: the definitions of what `require("@openzt")` returns. See `mod-scripting.md`.
--
-- Point a `require` alias at this file for completion and type checking, for example in a `.luaurc` beside your mod:
--     { "aliases": { "openzt": "path/to/openzt" } }
--
-- Names follow Rust conventions, not vanilla's: snake_case functions and string values, PascalCase types, no
-- `get_` prefix, `set_` for writers, `is_`/`has_` for predicates, `_count` for counts.

---------------------------------------------------------------------------------------------------
-- Basic values
---------------------------------------------------------------------------------------------------

-- Made only by zoo.text. What displays text takes nothing else from a mod; from the console it also takes a string.
export type Text = { read _text: never }
export type Tile = { x: number, y: number }
-- 0.0 to 1.0, where 1.0 is the most of the named quantity (hunger 1.0 is starving, happiness 1.0 is delighted).
-- Writing a value outside the range is an error. The game stores coarser numbers, so a read after a write may
-- differ slightly. Entity type properties from `get`/`set` are not converted.
export type Ratio = number
-- The game's calendar date, which it shows and which starts at 2001-01-01.
export type Date = { year: number, month: number, day: number }
export type Gender = "male" | "female" | "none"

---------------------------------------------------------------------------------------------------
-- Entity types (the definition shared by every entity of one kind)
---------------------------------------------------------------------------------------------------

-- Tank filters are "scenery" and the DRT helicopter is "vehicle". Effects and ambient decoration have no class and are
-- never listed. "item" types are what guests carry: `type_name` is the game's internal name, there are no entities of
-- them, and `get` answers the item's own characteristics (`ItemKey`).
export type EntityClass =
    "animal" | "guest" | "keeper" | "maintenance_worker" | "tour_guide"
    | "building" | "scenery" | "fence" | "tank_wall" | "path" | "food" | "item" | "rubble" | "vehicle"

export type EntityType = {
    class: (self: EntityType) -> EntityClass,
    -- The game's internal name, e.g. "lion", "bathroom", "boy": the configuration's `zt_type` for animals, guests,
    -- staff, fences, walls and tank filters, and its `zt_sub_type` for scenery, buildings, paths, food and rubble.
    type_name: (self: EntityType) -> string,
    -- The configuration's `zt_sub_type`, e.g. "m", "f", "y" of an animal or "f", "g" (gate) of a fence; "" for scenery,
    -- buildings, paths, food, rubble and items.
    subtype_name: (self: EntityType) -> string,
    name: (self: EntityType) -> string, -- as displayed
    has_tag: (self: EntityType, tag: string) -> boolean, -- mod extension tags
    attribute: (self: EntityType, key: string) -> string?, -- mod extension attributes

    -- Every configuration property (several hundred), by its snake_case field name, not vanilla's `cName` key. The
    -- keys of each class are listed below (`AnimalKey` and the rest). A value is a boolean, number, string or a new
    -- table of them (lists, id-to-value maps and records); nil where the type leaves it unset. A key the type does not
    -- have is an error. Settings the game keeps once for every type, such as `cSicklyAnimalPct` and the `c*Check`
    -- intervals, are not properties of a type and are not available; tricks are given by id and sounds by key.
    get: (self: EntityType, key: string) -> any,
    -- Writes flags, numbers, lists of numbers (`prey`, `used_thoughts`, `dirt`; `gawk_time`, `gawk_attr_time` and
    -- `task_availability` keep their length) and number-to-number maps (`compatible_animals`, `compatible_terrain`,
    -- `suitable_objects`, `esthetic_bonus`), replacing a list or map whole. Other keys raise: text, records, and what
    -- identifies a type or places its entities (`name_id`, the footprints, `is_transient`). It affects all instances.
    -- What was copied from the type when an entity was made (such as a building's price) stays.
    --
    -- What `scripts/main.luau` writes holds in every zoo: it is applied again each time the game reads the types from
    -- their configuration. What is written later, by a handler, a behaviour function or the console, lasts for that
    -- zoo: it is undone when the zoo is left, and the game may also undo it while setting a zoo up, so set what a zoo
    -- decides in a `zoo_loaded` handler. Nothing is saved with the zoo.
    --
    -- Also raises for a number the game's arithmetic cannot take: 0 for a fence's `life` or a guest's `max_energy`; an
    -- animal's `happiness_min`/`happiness_max`, `hunger_min`/`hunger_max` or `health_min`/`max_hits` equal to the other
    -- of its pair; an `offspring` outside 0 to 32; an `avoid_edges`, `crowd_radius` or `use_anim_count` outside 0 to 64.
    -- What the type already holds can always be written back.
    set: (self: EntityType, key: string, value: any) -> (),

    is_available: (self: EntityType) -> boolean,
    -- As research does, and recorded or undone as `set` is. Loading a zoo unlocks what the zoo's research or the
    -- player's rewards give, after `main.luau`'s writes are applied, so a lock there does not hold against them: lock
    -- such a type in a `zoo_loaded` handler. Items and user-made types are always available, and locking one raises.
    set_available: (self: EntityType, available: boolean) -> (),
    entities: (self: EntityType) -> { Entity },
}

---------------------------------------------------------------------------------------------------
-- Entities
---------------------------------------------------------------------------------------------------

-- A handle goes stale when its entity leaves the world and whenever the world is replaced, by a load or a new game,
-- even of the same save. A handle kept in `zoo.saved`'s table comes back from a load as a new one.
export type Entity = {
    -- Saved with the zoo, and reused from one world to the next: an ID means something only until the next load.
    id: (self: Entity) -> number,
    exists: (self: Entity) -> boolean, -- the only call that does not error on a stale handle
    type: (self: Entity) -> EntityType,
    class: (self: Entity) -> EntityClass,

    name: (self: Entity) -> string,
    set_name: (self: Entity, name: Text) -> (), -- raises for a blank name
    tile: (self: Entity) -> Tile, -- an error for an entity off the map
    -- As the player's move tool: false where it would not let the entity be dropped (an animal outside an exhibit, say).
    -- A unit leaves its building and drops what it was doing, and an escaped animal is boxed. Fences, tank walls, paths
    -- and permanent scenery such as the zoo entrance raise, as does an entity the player is moving. A building's users
    -- are turned out, paying as they go.
    move_to: (self: Entity, tile: Tile) -> boolean,
    rotation: (self: Entity) -> number, -- the direction it faces, 0 to 7, in eighths of a turn
    -- Units take any direction, until they next move. Other entities take 0, 2, 4 or 6, and raise where there is no
    -- room to turn; fences, tank walls and paths cannot be turned, nor can an entity the player is moving. A building's
    -- users are turned out, paying as they go.
    set_rotation: (self: Entity, rotation: number) -> (),
    height: (self: Entity) -> number, -- above the terrain under it, in the game's height units
    is_visible: (self: Entity) -> boolean,
    set_visible: (self: Entity, visible: boolean) -> (), -- a unit is hidden and shown again as it uses buildings
    is_selected: (self: Entity) -> boolean,
    exhibit: (self: Entity) -> Exhibit?, -- the one whose tile it stands on
    -- As the player's delete button, with no refund. A building's users are turned out, paying as they go. Permanent
    -- scenery raises. From a behaviour function it takes effect after all units have been updated: the handle stays
    -- valid until then, and removing it again does nothing.
    remove: (self: Entity) -> (),
}

-- Calling a method on an entity of another class is an error.
--
-- A need's Ratio is the game's value between a minimum and a maximum of its type, clamped. The game also keeps a
-- pending change for each need, which its checks add to and its next status update folds into the value; the value is
-- read, as the game's panels and behaviour do. Writing a need drops the pending change. The game goes on changing needs
-- from there.

-- Anything that walks, swims or flies: animals, guests, staff and vehicles.
export type Unit = Entity & {
    -- The game's own name for the unit's goal, in snake_case: "none", "random", "special", "site", "habitat",
    -- "building", "go_to_entrance", "enter_building", "leave_building", "do_building", "eat", "eat_standing",
    -- "eating_standing", "habitat_duties", "capturing", "gawk", "leave", "keeper_food", "other_food", "chase",
    -- "avoid", "viewing_area", "guide_duties", "maint_duties", "sick", "drink_water", "target_building",
    -- "surface_breath", "trick_food", "enter_tank", "exit_tank", "scenery", "do_scenery", "return_to_building",
    -- "recover_from_water", "drown_in_water", "go_to_show", "return_from_show"; "unknown" for any other.
    goal: (self: Unit) -> string,
    target: (self: Unit) -> Entity?, -- what the current step of the goal is aimed at, else what the goal is
    speed: (self: Unit) -> number, -- position units a second (a tile is 64); kept while the unit stands still
    is_moving: (self: Unit) -> boolean,
    -- False when no path leads there. The unit drops what it was doing and walks. True does not mean it will arrive: the
    -- unit's own AI can turn it elsewhere at once. Raises for a unit the player is moving.
    walk_to: (self: Unit, tile: Tile) -> boolean,
    is_in_show: (self: Unit) -> boolean,
}

export type Animal = Unit & {
    gender: (self: Animal) -> Gender,
    is_young: (self: Animal) -> boolean,

    -- From the type's happiness_min to happiness_max (-100 to 100 unless configured).
    happiness: (self: Animal) -> Ratio,
    set_happiness: (self: Animal, value: Ratio) -> (),
    -- From the type's hunger_min to hunger_max (0 to 100); 1.0 is starving.
    hunger: (self: Animal) -> Ratio,
    set_hunger: (self: Animal, value: Ratio) -> (),
    -- From the type's health_min to max_hits.
    health: (self: Animal) -> Ratio,
    set_health: (self: Animal, value: Ratio) -> (), -- 0.0 makes it sick

    is_sick: (self: Animal) -> boolean,
    -- A sick animal is one at its least health. `false` cures it as a keeper does, to full health.
    set_sick: (self: Animal, sick: boolean) -> (),
    is_sleeping: (self: Animal) -> boolean,
    is_escaped: (self: Animal) -> boolean,
    is_boxed: (self: Animal) -> boolean,
    is_egg: (self: Animal) -> boolean,
    is_dying: (self: Animal) -> boolean,
    kill: (self: Animal) -> (), -- dies as of old age: it is removed once its death has played out
    mate: (self: Animal) -> Animal?,
    prey: (self: Animal) -> Unit?,
    sell_price: (self: Animal) -> number, -- not rounded
}

-- The bounds of a guest's needs are the same for every guest type and not configurable: happiness -100 to 100, the
-- others 0 to 100.
export type Guest = Unit & {
    happiness: (self: Guest) -> Ratio,
    set_happiness: (self: Guest, value: Ratio) -> (),
    hunger: (self: Guest) -> Ratio, -- 1.0 is starving
    set_hunger: (self: Guest, value: Ratio) -> (),
    thirst: (self: Guest) -> Ratio, -- 1.0 is parched
    set_thirst: (self: Guest, value: Ratio) -> (),
    bathroom: (self: Guest) -> Ratio, -- 1.0 is the most urgent need of one
    set_bathroom: (self: Guest, value: Ratio) -> (),
    energy: (self: Guest) -> Ratio, -- 1.0 is fully rested; the game counts tiredness, so this is its inverse
    set_energy: (self: Guest, value: Ratio) -> (),

    favourite_species: (self: Guest) -> string?, -- an animal's `type_name`
    seen_species: (self: Guest) -> { string }, -- the animals last looked at, at most five, oldest first
    items: (self: Guest) -> { string }, -- the game's internal names of what the guest carries, trash included
    -- As a purchase: food and drink are consumed at once. False when no building type sells the item, or the guest
    -- cannot carry it.
    give_item: (self: Guest, item: EntityType) -> boolean,
    -- Adds to the guest's thoughts. A thought is saved as a string id, so the text takes no arguments, and the console
    -- cannot pass a string. It is shown in the language of the game that loads it.
    think: (self: Guest, thought: Text) -> (),
    is_leaving: (self: Guest) -> boolean, -- has decided to leave, or is on the way out
    leave: (self: Guest) -> (),
}

export type Staff = Unit & {
    monthly_wage: (self: Staff) -> number, -- per type, not per person
    assigned_exhibits: (self: Staff) -> { Exhibit },
    assign: (self: Staff, exhibit: Exhibit) -> boolean, -- false where the game would not let this one serve it
    unassign: (self: Staff, exhibit: Exhibit) -> (),
    fire: (self: Staff) -> (), -- as `remove`: from a behaviour function, after all units have been updated
}

export type Building = Entity & {
    price: (self: Building) -> number,
    set_price: (self: Building, price: number) -> (), -- kept within the type's `low_cost` to `high_cost`
    users: (self: Building) -> { Unit },
    total_user_count: (self: Building) -> number,
    user_count_this_month: (self: Building) -> number,
    user_count_last_month: (self: Building) -> number,
    total_income: (self: Building) -> number,
    income_this_month: (self: Building) -> number,
    income_last_month: (self: Building) -> number,
    total_upkeep: (self: Building) -> number,
    built_on: (self: Building) -> Date,
    -- Which of the type's upgrades is in use, counting from 0 in order of upkeep; 0 also for a type with none.
    upgrade_level: (self: Building) -> number,
}

-- Fences and tank walls.
export type Fence = Entity & {
    is_broken: (self: Fence) -> boolean,
    break_down: (self: Fence) -> (), -- raises for a fence that never wears, such as a zoo wall or tank wall
    repair: (self: Fence) -> (), -- restores its whole condition
    -- What is left of the type's life: 1.0 is as new, 0.0 broken. 1.0 for a type without a life.
    condition: (self: Fence) -> Ratio,
    -- Wears or mends the fence to that share of its life. 0.0 breaks it as `break_down` does, and a broken fence given
    -- more is repaired. A fence worn to its type's `decayed_life` or below looks worn and is reported to the staff,
    -- as by wear. Raises for a fence that never wears, as `break_down` does.
    set_condition: (self: Fence, value: Ratio) -> (),
}

---------------------------------------------------------------------------------------------------
-- Exhibits (not entities)
---------------------------------------------------------------------------------------------------

-- A handle is to one exhibit until the game destroys it: when it is removed or merged into another, when a tank is split
-- into land exhibits, when an edit to its walls turns land into a tank or back, and whenever the world is replaced. One
-- kept in `zoo.saved`'s table comes back from a load as a new handle to the same exhibit. Only `exists` works on a stale
-- handle.
export type Exhibit = {
    exists: (self: Exhibit) -> boolean,
    name: (self: Exhibit) -> string,
    -- As the player renaming it, cheat names included. Raises for a blank name.
    set_name: (self: Exhibit, name: Text) -> (),
    entrance: (self: Exhibit) -> Tile, -- the tile inside the gate; an error for an exhibit without one
    tiles: (self: Exhibit) -> { Tile },

    -- The habitat fences and tank walls around it, worn or not, whose condition decides its `deterioration`. A fence
    -- between two exhibits can be in both lists.
    fences: (self: Exhibit) -> { Fence },

    -- What stands on its tiles now. Those of a neighbouring exhibit joined to it, as a show tank is, are not counted.
    animals: (self: Exhibit) -> { Animal },
    species: (self: Exhibit) -> { string }, -- the `type_name`s of `animals`
    scenery: (self: Exhibit) -> { Entity },
    buildings: (self: Exhibit) -> { Building },
    keepers: (self: Exhibit) -> { Staff }, -- the keepers assigned to it, wherever they are

    -- Over `animals`, as they are now. The average and the counts are 0 while there are none.
    average_happiness: (self: Exhibit) -> Ratio,
    angry_animal_count: (self: Exhibit) -> number,
    sick_animal_count: (self: Exhibit) -> number,
    hungry_animal_count: (self: Exhibit) -> number,
    attractiveness: (self: Exhibit) -> number, -- the sum of the animals' types' `attractiveness`
    -- What the game found at its last check of the fences: 0.0 none to repair, 0.5 a worn one, 1.0 a broken one.
    deterioration: (self: Exhibit) -> Ratio,

    total_donations: (self: Exhibit) -> number,
    donations_this_month: (self: Exhibit) -> number, -- game months
    donations_last_month: (self: Exhibit) -> number,
    total_upkeep: (self: Exhibit) -> number,

    tank: (self: Exhibit) -> Tank?,
}

-- Heights and levels are in the steps the tank dialog raises and lowers a tank by.
export type Tank = {
    height: (self: Tank) -> number,
    set_height: (self: Tank, height: number) -> (), -- raises outside what the tank dialog allows; costs nothing
    water_level: (self: Tank) -> number,
    is_filled: (self: Tank) -> boolean, -- set to be filled, whatever the level
    set_filled: (self: Tank, filled: boolean) -> (), -- raises when something in the tank keeps it as it is
    water: (self: Tank) -> "fresh" | "salt", -- what it holds, or will when filled
    purity: (self: Tank) -> Ratio, -- 1.0 is clean, the `initialWaterPurity` setting
    set_purity: (self: Tank, purity: Ratio) -> (),
}

---------------------------------------------------------------------------------------------------
-- The zoo
---------------------------------------------------------------------------------------------------

export type Cash = {
    balance: () -> number,
    -- `set_balance` and `add` raise `money_changed` with the reason "script".
    set_balance: (amount: number) -> (),
    add: (amount: number) -> (), -- negative to take
    donate: (amount: number) -> (), -- recorded as a donation; raises for a negative amount
}

-- The ratings are the status panel's 0 to 100 as ratios, from the game's last rating check; animal and guest ratings
-- are 0 while there are none. The need counts are from the same check. The other counts are current.
export type Status = {
    rating: () -> Ratio,
    animal_rating: () -> Ratio,
    guest_rating: () -> Ratio,
    animal_count: () -> number,
    species_count: () -> number,
    guest_count: () -> number,
    hungry_guest_count: () -> number,
    thirsty_guest_count: () -> number,
    tired_guest_count: () -> number,
    bathroom_guest_count: () -> number,
    max_guests: () -> number,
    -- Saved with the zoo, as saved data of the mod which set it (see `zoo.saved`), in place of the game's setting. A zoo
    -- where no script set it has the setting's value again after a load.
    set_max_guests: (value: number) -> (),
    admission_price: () -> number,
    set_admission_price: (price: number) -> (), -- the adult price, kept within the game's limits
}

-- "normal" is the default, and always shown. "low" is dropped if the same text was shown recently. "high" is shown in
-- the game's urgent colour.
export type MessageOptions = { priority: ("low" | "normal" | "high")? }

---------------------------------------------------------------------------------------------------
-- Events. Delivered at the tick after they happen, so a subject may already be gone. All handlers together get 20 ms of
-- a tick (`script_tick_budget_ms` under `[dev]` in openzt.toml); those there is no time for run in the next, in order.
---------------------------------------------------------------------------------------------------

-- Loading a zoo, starting a new one and tearing one down raise nothing but `zoo_loaded`.
export type Events = {
    month_started: { date: Date },
    day_started: { date: Date },

    entity_added: { entity: Entity },
    entity_removed: { id: number, type: EntityType },
    -- The player paid to build: an object the build tool placed, or nothing that is an entity (terrain, a tank's walls,
    -- a moved gate). Not for buying animals or hiring staff, nor for what undo puts back.
    player_built: { entity: Entity?, cost: number },
    -- The player took it out with the bulldozer, the delete key, a panel's button, a cheat or a change to a tank, and
    -- `refund` came back. Not for `remove` or `fire` from a script, what undo takes away, or what the game removes itself.
    player_sold: { id: number, type: EntityType, refund: number },
    -- As `player_sold` with nothing paid back: a member of staff fired, or what is worth nothing. One of the two is raised
    -- for each removal, after its `entity_removed`; undoing a removal raises neither.
    player_removed: { id: number, type: EntityType },

    animal_bought: { animal: Animal, cost: number }, -- with the build tool; not by `spawn` or undo
    -- For each baby born alive. `parent` is the mother, or the father without one.
    animal_born: { animal: Animal, parent: Animal? },
    -- For each egg laid by a species which lays them, instead of `animal_born`; `animal` is the egg.
    egg_laid: { animal: Animal, parent: Animal? },
    egg_hatched: { animal: Animal },
    animal_grew_up: { animal: Animal },
    -- By its health check or needs, or by `set_sick` or `set_health`.
    animal_fell_sick: { animal: Animal },
    animal_died: { animal: Animal }, -- as its death begins, or as it is eaten; it may be gone by the next tick
    animal_escaped: { animal: Animal, exhibit: Exhibit? }, -- the exhibit it got out of
    -- An escaped animal is boxed, or inside an exhibit again, however it got there. Not for one which dies or is sold.
    animal_recaptured: { animal: Animal },

    guest_arrived: { guest: Guest }, -- through the entrance, not by `spawn`
    guest_left: { id: number }, -- left the zoo, rather than eaten or drowned
    donation_made: { amount: number, exhibit: Exhibit? }, -- every donation recorded, `cash.donate`'s included
    -- A guest paid at a building, for goods, its use or a show. Nothing for what is free.
    purchase_made: { guest: Guest, building: Building, amount: number },

    -- As `Exhibit` handles live and go stale: merging, splitting and turning land into a tank remove and create them.
    exhibit_created: { exhibit: Exhibit },
    exhibit_removed: { name: string },
    fence_broke: { fence: Fence },
    show_started: { exhibit: Exhibit },
    show_ended: { exhibit: Exhibit, aborted: boolean }, -- `aborted` unless every performer finished

    research_completed: { name: string }, -- as displayed, as for `complete_research`
    award_granted: { award: number },
    -- `goal` counts the scenario's goals from 1 in the order it lists them, leaving out the groups which hold others.
    -- `state` is 0 pending, 1 complete, 2 failed or 3 timed out.
    goal_changed: { goal: number, state: number },
    -- Every change to the cash. `amount` is the difference, and `reason` its source: "admissions", "show_admissions",
    -- "concessions", "donations", "endowment", "construction", "construction_refunds", "animals", "animal_refunds",
    -- "animal_care", "animal_food", "keeper_wages", "maintenance_wages", "guide_wages", "upkeep", "marketing" or
    -- "research", as the finance report records it; "scenario" for cash a scenario sets or adds; or "script" for
    -- `cash.set_balance`, `cash.add` and the console's `add_cash`, when `mod` is the ID of the mod which did it, or
    -- "console". A handler which changes the cash raises another at the next tick, so guard against answering it.
    money_changed: { amount: number, reason: string, mod: string? },
    -- One of the two, when a name box or `set_name` changes a name.
    renamed: { entity: Entity?, exhibit: Exhibit? },
    -- The first event after a zoo is loaded or a new one started. Set here what the zoo decides, such as availability
    -- and other entity type values.
    zoo_loaded: {},
}

---------------------------------------------------------------------------------------------------
-- Behaviour functions
---------------------------------------------------------------------------------------------------

-- `zoo.behavior("sulk", fn)` in the mod `my_mod` is called from behaviour data as `my_mod.sulk(50)`; from the console it is
-- `console.sulk`. A name is letters, digits and `_`, and with the mod ID at most 127 bytes. In data an argument is at
-- most 31 bytes and all of them with their commas at most 127, with spaces and quotes removed. Registering a name again
-- replaces the function.
--
-- The function runs once a tick, inside the unit's update, while the call is the unit's current one. "running" keeps it
-- current, "next" moves to the set's next call in the same tick, and "abort" discards the rest of the set. So does a
-- function that raises or returns anything else, which is logged the first time, and a name no mod has: a call placed
-- early in a set cuts off the rest when its mod is absent, disabled or failed, in OpenZT and in the unmodded game, and a
-- save keeps the call after the mod is removed. So put your calls last. A function that exceeds the time or memory limit
-- disables its mod.
--
-- It cannot `remove`, `move_to` or `walk_to` its own unit. What it removes (with `remove` or `fire`, or a name which is
-- one of the game's cheats) leaves the world after all units have been updated.
export type Call = {
    first_tick: boolean, -- true again after a load
    data: { [string]: any }, -- lasts as long as this call; not saved
    number: (self: Call, index: number) -> number, -- from 1; raises where there is no such number
    string: (self: Call, index: number) -> string,
}

export type CallResult = "running" | "next" | "abort"

---------------------------------------------------------------------------------------------------
-- The module
---------------------------------------------------------------------------------------------------

-- A mod's `scripts/main.luau` runs once, at startup, when the entity and item types have loaded and before any zoo.
export type Zoo = {
    version: number,

    on: <E>(event: keyof<Events>, handler: (E) -> ()) -> (),
    behavior: (name: string, fn: (unit: Unit, call: Call) -> CallResult) -> (),

    -- `cash`, `status`, `date`, `spawn`, `message`, `grant_award` and `complete_research` are errors while no game is
    -- running.
    animals: () -> { Animal },
    guests: () -> { Guest },
    staff: () -> { Staff }, -- keepers, maintenance workers and tour guides
    buildings: () -> { Building },
    exhibits: () -> { Exhibit },
    entities: (class: EntityClass?) -> { Entity },
    entity: (id: number) -> Entity?,
    entity_at: (tile: Tile) -> { Entity },
    is_selected: () -> Entity?,
    types: (class: EntityClass?) -> { EntityType },
    -- Without `subtype_name`, the default subtype of that name, or else its first.
    find_type: (class: EntityClass, type_name: string, subtype_name: string?) -> EntityType?,

    -- As the player's build tool, at no cost and with nothing to undo, whether or not the type is locked. nil where the
    -- tool would not let it be placed. Items, fences, tank walls, paths, vehicles and permanent scenery and buildings
    -- raise.
    spawn: (type: EntityType, tile: Tile) -> Entity?,

    cash: Cash,
    status: Status,
    date: () -> Date,
    is_paused: () -> boolean,

    -- `key` is a message of the mod's locale files, or `message.attribute`. Raises where there is no such message or
    -- `args` lacks something it asks for. It is formatted when shown. The console has no locale files of its own and
    -- writes `mod_id:message`.
    text: (key: string, args: { [string]: string | number }?) -> Text,
    message: (text: Text, options: MessageOptions?) -> (),
    grant_award: (award: number) -> (), -- the `id` of an award*.cfg; nothing changes if the zoo has it
    -- Completes the first unfinished research program displayed as `name` in the game's language, without the dialog.
    -- Nothing changes if every one is complete, and a name no program has raises.
    complete_research: (name: string) -> (),

    -- A whole number from `low` to `high`, both included, from the game's generator; at most 2^30 of them. Use it rather
    -- than `math.random`, which is Luau's own generator.
    random: (low: number, high: number) -> number,
    -- The mod's one table of state, kept with the zoo. Every call returns the same table, a later one adding the
    -- defaults it has none of yet; `defaults` itself is copied. When a zoo is loaded or a new one started, its contents
    -- are replaced before the next event: the defaults, and over them what the zoo saved, key by key at the top level.
    -- So one with a default comes back if set to nil, and so does a table the defaults have inside another. In
    -- `main.luau` there is no zoo yet, and what is written there does not reach one.
    --
    -- Tables inside it are filled in place, so a script may hold on to one. One at a path where the defaults have a
    -- table stays good for good, unless a zoo saved something other than a table there. Any other stays good only while
    -- the zoo loaded has a table at its path: otherwise it is no longer part of the saved table. A table held under two
    -- keys stays under one of them, and a frozen one or one with a metatable is replaced by a new one. If the saved
    -- table itself is frozen it can't be filled: that is logged, and saving keeps what the zoo had.
    --
    -- It is saved as it is when the zoo is saved: booleans, numbers, strings, buffers, vectors, handles to entities,
    -- exhibits, tanks and entity types, and tables of these without metatables, keyed by strings, numbers and booleans.
    -- `defaults` holding anything else raises; such a value written later is left out of the save and logged, as are a
    -- table that holds itself and tables more than 32 deep. A table in two places is saved as two. At most 256 KiB a
    -- mod is kept; over that the zoo keeps what it had, and it is logged. A handle from before the last load is saved
    -- stale.
    --
    -- The data of a mod that is disabled or failed is kept. That of a mod no longer installed is named to the player
    -- when the zoo is loaded and dropped when it is saved.
    saved: <T>(defaults: T) -> T,
    -- To the OpenZT log with the mod's ID, at the `info` level: set `level = "info"` under `[logging]` in openzt.toml to
    -- see it, and what `print` writes.
    log: (message: string) -> (),
}

---------------------------------------------------------------------------------------------------
-- The keys of `EntityType:get` and `set`, by class. Generated from the game's structures.
---------------------------------------------------------------------------------------------------

-- BEGIN GENERATED KEYS
export type BFEntityKey =
    "anim_section" | "anim_table" | "available_at_startup" | "avoid_edges" | "default_subtype" | "depth"
    | "draws_late" | "elements" | "expansion_id" | "footprintx" | "footprinty" | "footprintz" | "force_shadow_black"
    | "has_shadow_images" | "has_underwater_section" | "height" | "hit_threshold" | "icon_names" | "icon_zoom"
    | "is_color_replaced" | "is_tall" | "is_transient" | "movable" | "placement_footprintx" | "placement_footprinty"
    | "placement_footprintz" | "replace_color_aux" | "replace_color_count" | "replace_color_palettes"
    | "replace_color_starts" | "rubbleable" | "show" | "sound_section" | "sound_table" | "use_numbers_in_name"
    | "user_data" | "uses_placement_cube" | "uses_real_shadows" | "walkable" | "walkable_by_tall" | "zt_sub_type"
    | "zt_type"
export type SceneryKey = BFEntityKey
    | "auto_rotate" | "blocks_los" | "dead_on_flat_water" | "dead_on_land" | "dead_state_height" | "dead_underwater"
    | "deletable" | "era" | "esthetic_bonus" | "esthetic_weight" | "foliage" | "food" | "forces_scenery_rubble"
    | "gawk_only_from_front" | "habitat" | "help_id" | "info_image_name" | "land" | "location" | "max_food_units"
    | "name_id" | "needs_confirm" | "only_swims" | "purchase_cost" | "rock" | "selectable" | "stink" | "submerge"
    | "surface" | "swims" | "underwater" | "used_thoughts" | "uses_tree_rubble"
export type TankFilterKey = SceneryKey
    | "decay_time" | "decayed_atten" | "decayed_health" | "decayed_sound" | "filter_clean_amount"
    | "filter_decayed_clean_amount" | "filter_delay" | "filter_upkeep" | "healthy_atten" | "healthy_sound"
    | "starting_health"
export type BuildingKey = SceneryKey
    | "adult_change" | "alternate_panel_title" | "ambient_sound" | "ambient_sound_atten" | "bathroom_change"
    | "child_change" | "color_default_palette" | "color_titles" | "color_ui_info" | "commerce" | "default_cost"
    | "direct_entrance" | "draw_user" | "energy_change" | "exhibit_viewer" | "hide_building" | "hide_commerce_info"
    | "hide_cost_change" | "hide_regular_info" | "hide_user" | "high_cost" | "holds_onto_user" | "hunger_change"
    | "i_capacity" | "idler" | "low_cost" | "max_use_period" | "med_cost" | "min_use_period" | "price_factor"
    | "random_use" | "removes" | "return_building" | "sells" | "set_letter_facing" | "shelter" | "slots"
    | "strict_building_capacity" | "thirst_change" | "time_inside" | "toy_satisfaction" | "upgrades" | "upkeep"
    | "use_anim_count" | "use_random_slot" | "use_sound" | "use_sound_atten" | "use_sound_loops" | "user_in_anim"
    | "user_load_anim" | "user_stays_outside" | "user_teleports_inside" | "user_tracker"
    | "user_uses_entrance_as_emergency_exit" | "user_uses_exit"
export type PathKey = SceneryKey
    | "material" | "shape_map_head"
export type FoodKey = SceneryKey
    | "keeper_food_type"
export type RubbleKey = SceneryKey
    | "explosion_sound" | "explosion_sound_atten"
export type FenceKey = SceneryKey
    | "break_sound_atten" | "break_sound_name" | "close_sound_atten" | "close_sound_name" | "decayed_delta"
    | "decayed_life" | "indestructible" | "is_climbable" | "is_electrified" | "is_habitat_fence" | "is_jumpable"
    | "is_plain" | "is_tank_fence" | "is_zoo_wall" | "life" | "no_draw_water" | "open_sound_atten"
    | "open_sound_name" | "see_through" | "strength"
export type TankWallKey = FenceKey
    | "portal_close_sound" | "portal_close_sound_atten" | "portal_open_sound" | "portal_open_sound_atten"
export type BFUnitKey = BFEntityKey
    | "fast_anim_speed" | "fast_rate" | "help_id" | "max_height" | "medium_anim_speed" | "medium_rate"
    | "min_height" | "name_id" | "purchase_cost" | "slow_anim_speed" | "slow_rate" | "unknown_11c" | "unknown_120"
    | "unknown_124"
export type UnitKey = BFUnitKey
    | "fast_anim_speed_water" | "info_image_name" | "list_image_name" | "map_footprint" | "medium_anim_speed_water"
    | "only_underwater" | "skip_trick_chance" | "skip_trick_happiness" | "slow_anim_speed_water" | "surface"
    | "swims" | "trick_list" | "underwater" | "unknown_144" | "unknown_148" | "unknown_14c" | "unknown_vector_188"
    | "unknown_vector_194" | "unknown_vector_1a0"
export type AnimalKey = UnitKey
    | "all_crowded_change" | "ambients_name" | "angry_habitat_change" | "anim_root" | "animal_density"
    | "attractiveness" | "babies_attack" | "baby_born_change" | "baby_to_adult" | "bash_strength" | "box_footprint"
    | "boxed_icon_zoom" | "breath_increment" | "breath_threshold" | "building_use_chance" | "captivity"
    | "chase_animal_chance" | "climbs_cliffs" | "compatible_animals" | "compatible_terrain" | "crowd"
    | "crowd_happiness_change" | "crushes_fences" | "death_chance" | "depth_change" | "depth_max" | "depth_min"
    | "dino_zoodoo" | "dirt_chance" | "dirty_increment" | "dirty_threshold" | "drink_water_chance" | "eats_eggs"
    | "egg_footprint" | "egg_icon_zoom" | "elevation_pref" | "energy_increment" | "energy_min" | "energy_threshold"
    | "enter_land_chance" | "enter_tank_chance" | "enter_water_chance" | "era" | "extremely_murky_water_change"
    | "extremely_murky_water_health_change" | "extremely_murky_water_threshold" | "faces_y_offset" | "family"
    | "family_name" | "flies" | "food_unit_value" | "general_info_text_name" | "genus" | "genus_name"
    | "giant_zoodoo" | "habitat" | "habitat_preference" | "habitat_size" | "happiness_max" | "happiness_min"
    | "happy_habitat_change" | "happy_reproduce_threshold" | "health_min" | "heli_recovery" | "hunger_increment"
    | "hunger_max" | "hunger_min" | "hunger_threshold" | "hungry_health_change" | "initial_happiness" | "is_climber"
    | "is_jumper" | "is_man_eater" | "is_special_animal" | "keep_moving" | "keeper" | "keeper_arrives_change"
    | "keeper_arrives_change_amphibious" | "keeper_food_type" | "keeper_food_units_eaten" | "keeper_frequency"
    | "land_needed" | "lays_eggs" | "location" | "mating_type" | "max_dirty" | "max_energy" | "max_hits"
    | "min_dirty" | "min_hatch_hits" | "min_test_fence_chance" | "murky_water_change" | "murky_water_health_change"
    | "murky_water_threshold" | "need_shelter" | "need_toys" | "needed_food" | "no_food_change" | "no_mate_change"
    | "not_enough_keepers_change" | "number_animals_max" | "number_animals_min" | "number_max_change"
    | "number_min_change" | "offspring" | "other_animal_angry_change" | "other_animal_sick_change" | "other_food"
    | "pct_habitat" | "pct_hits" | "plaque_image_name" | "poo_water_impact" | "preattack" | "pref_icon"
    | "pref_icon_id" | "prey" | "rampage_chance" | "rampage_threshold" | "rampage_time_max" | "rampage_time_min"
    | "reproduction_chance" | "reproduction_interval" | "reset_prey_position" | "rock_pref" | "salinity_change"
    | "salinity_health_change" | "sick_chance" | "sick_change" | "sick_random_chance" | "sick_time" | "small_zoodoo"
    | "social" | "space_pref" | "species" | "stay_sick" | "suitable_objects" | "test_fence_chance"
    | "test_fence_chance_drop" | "test_fence_offset" | "time_death" | "time_to_hatch" | "tree_pref"
    | "underwater_needed" | "unknown_204" | "unknown_208" | "unknown_28c" | "unknown_334" | "unknown_338"
    | "unknown_33c" | "unknown_340" | "unknown_string_1cc" | "very_angry_habitat_change" | "very_murky_water_change"
    | "very_murky_water_health_change" | "very_murky_water_threshold" | "water_needed" | "zap_happiness_change"
export type GuestKey = UnitKey
    | "angry_animal_change1" | "angry_animal_change2" | "angry_animal_change3" | "angry_bathroom_change"
    | "angry_energy_change" | "angry_food_change" | "angry_thirst_change" | "angry_trash_change"
    | "animal_in_row_change" | "bathroom_check" | "bathroom_increment" | "bathroom_threshold"
    | "buy_souvenir_chance_high" | "buy_souvenir_chance_med" | "buy_souvenir_check" | "chase_check"
    | "crowded_viewing_change" | "crowded_viewing_threshold" | "different_species_change"
    | "different_species_threshold" | "energy_check" | "energy_increment" | "energy_threshold"
    | "environment_effect_check" | "escaped_animal_change" | "gawk_attr_time" | "gawk_time" | "happy_animal_change1"
    | "happy_animal_change2" | "happy_esthetic_change" | "hunger_check" | "hunger_increment" | "hunger_threshold"
    | "initial_happiness" | "leave_chance_done" | "leave_chance_high" | "leave_chance_low" | "leave_chance_med"
    | "leave_zoo_check" | "like_animals_check" | "max_energy" | "mimic_chance" | "object_esthetic_threshold"
    | "preferred_animal_change" | "preferred_food_change" | "price_angry1_change" | "price_happy1_change"
    | "saw_animal_reset" | "sick_animal_change" | "sick_chance" | "sick_change" | "sick_palette_map"
    | "stand_and_eat_change" | "stink_threshold" | "tap_wall_chance" | "test_fence_chance" | "thirst_increment"
    | "thirst_threshold" | "thirsty_check" | "trash_check" | "trash_in_tile_threshold"
    | "vandalized_objects_in_tile_threshold" | "viewing_area_check" | "zap_happiness_hit"
export type StaffKey = UnitKey
    | "chase_check" | "dirty_flags" | "duties_text_id" | "general_info_text_name" | "monthly_cost"
    | "plaque_image_name" | "training_icon_list" | "training_tooltip_ids" | "weapon_range" | "work_check"
export type KeeperKey = StaffKey
    | "clean_tank_pct" | "clean_tank_threshold" | "clean_time" | "dirt" | "food_per_tile" | "food_units_second"
    | "heal_units_second"
export type MaintenanceWorkerKey = StaffKey
    | "clean_trash_radius" | "clear_invalid_list_interval" | "fix_fence_modifier" | "task_availability"
export type TourGuideKey = StaffKey
    | "crowd_check" | "crowd_radius" | "follow_chance" | "inform_guest_time" | "max_group_size" | "tour_guide_bonus"
export type VehicleKey = StaffKey
    | "loop_sound_atten" | "loop_sound_name"
export type ItemKey =
    "adult_happy_delta" | "bathroom_delta" | "child_happy_delta" | "consume_now" | "consumed_thought_id"
    | "energy_delta" | "hunger_delta" | "icon" | "name_id" | "remove_when_consumed" | "thirst_delta"
    | "trash_when_consumed"
-- END GENERATED KEYS

return (nil :: any) :: Zoo
