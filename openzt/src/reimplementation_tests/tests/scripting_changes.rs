//! The writers of the scripting API against the loaded test zoo: each change read back, kept over a simulated day and a
//! save and load, and made from handlers of the events about its subject.

use std::time::Duration;

use openzt_detour::generated::{
    ztmapview::{HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE, HANDLE_RIGHT_BUTTON_UP, PICK_UP_SELECTED_ENTITY, SET_SELECTED_ENTITY_0},
    ztui_general::GET_MAPVIEW,
};

use super::map_writers::list_values;
use super::world_effects::spawn;
use crate::bfentity::geometry::{get_tile, tile_at, world_map};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::sim_script::{load_zoo_file, save_zoo_file};
use crate::reimplementation_tests::sim_trace::{temp_entity_valid, tile_to_screen};
use crate::scripting::{events, execute_within, reset_console, types_of_class};
use crate::util::{get_from_memory, save_to_memory};

/// Set while the map view's move tool holds an entity.
const MAP_VIEW_MOVING: u32 = 0x40c;
const APP_RVA: u32 = 0x0023_8148;
const GAME_MGR_RVA: u32 = 0x0023_8048;
const GAME_MGR_RUNNING: u32 = 4;
const GAME_TICK_MS_RVA: u32 = 0x0023_94b8;
const SCENARIO_MGR_RVA: u32 = 0x0023_8ff8;
const SCENARIO_TICK_MS: u32 = 0x14;
/// A day of the game's calendar, in the milliseconds `updateSim` takes.
pub(super) const DAY_MS: u32 = 12_000;
const TICK_MS: u32 = 55;

/// Where the scenario and game managers count the milliseconds toward their next step, which a load does not reset.
pub(super) fn tick_accumulators() -> [u32; 2] {
    let base = get_module_base("zoo.exe") as u32;
    [get_from_memory::<u32>(base + SCENARIO_MGR_RVA) + SCENARIO_TICK_MS, base + GAME_TICK_MS_RVA]
}

/// Ticks the whole simulation for `milliseconds`.
pub(super) fn simulate(milliseconds: u32) {
    let app = get_module_base("zoo.exe") as u32 + APP_RVA;
    for _ in 0..milliseconds / TICK_MS {
        // SAFETY: the game's app and managers are live, and this runs on the game thread.
        unsafe { crate::ztapp::update_sim(app, TICK_MS) };
    }
}

pub(super) fn set_running(running: u8) -> u8 {
    let manager: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + GAME_MGR_RVA);
    let was = get_from_memory(manager + GAME_MGR_RUNNING);
    save_to_memory(manager + GAME_MGR_RUNNING, running);
    was
}

/// Runs `code` with `zoo` the API and `raises(text, f, ...)` asserting that a call errors with `text`. Globals last from
/// one call to the next.
pub(super) fn check(failures: &mut Vec<String>, what: &str, code: &str) {
    let code = format!(
        "zoo = require('@openzt')
        function raises(text, f, ...)
            local ok, e = pcall(f, ...)
            assert(not ok and string.find(tostring(e), text, 1, true), `expected '{{text}}': {{ok}} {{e}}`)
        end
        function near(value, expected, what)
            assert(math.abs(value - expected) <= 0.011, `{{what}} is {{value}}, not {{expected}}`)
        end
        {code}"
    );
    if let Err(e) = execute_within(&code, Duration::from_secs(300)) {
        failures.push(format!("{what}: {e}"));
    }
}

/// The entities of the test zoo the changes are made to, one of each class, placed where the zoo lacks one.
pub(super) fn prepare_subjects(failures: &mut Vec<String>) {
    let paths: Vec<u32> = globals()
        .ztworldmgr()
        .entity_array()
        .filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + 0x128) != 0)
        .filter(|&entity| get_from_memory::<u32>(get_from_memory::<u32>(entity + 0x128)) == 0x0063_049c)
        .collect();
    let Some(&path) = paths.first() else {
        failures.push("the test zoo has no path".to_string());
        return;
    };
    // SAFETY: the path is a live entity.
    let tile = unsafe { get_tile(path) };
    for class in ["guest", "keeper", "building"] {
        let have = execute_within(&format!("return #require('@openzt').entities('{class}')"), Duration::from_secs(60));
        if have.as_deref() == Ok("0") && !types_of_class(class).into_iter().any(|entity_type| spawn(entity_type, tile).is_ok()) {
            failures.push(format!("the zoo has no {class} and none could be placed"));
        }
    }
    check(
        failures,
        "the subjects",
        "local function exhibited(class)
            for _, e in zoo.entities(class) do
                if e:exhibit() then return e end
            end
        end
        animal = exhibited('animal')
        assert(animal, 'no animal is in an exhibit')
        guests = zoo.guests()
        assert(#guests >= 3, `only {#guests} guests`)
        guest, leaver, walker = guests[1], guests[2], guests[3]
        keeper = zoo.entities('keeper')[1]
        building = zoo.buildings()[1]
        home = animal:exhibit()
        for _, x in zoo.exhibits() do
            if x:tank() then pool = x break end
        end
        assert(pool, 'no exhibit is a tank')
        for _, f in zoo.entities('fence') do
            if pcall(f.break_down, f) then
                f:repair()
                fence = f
                break
            end
        end
        assert(fence, 'no fence can be broken')",
    );
}

/// Sets every need, sickness and the price, checking what reads back and what is refused.
fn check_values(failures: &mut Vec<String>) {
    check(
        failures,
        "an animal's needs",
        "animal:set_sick(true)
        assert(animal:is_sick() and animal:health() == 0, `sick at {animal:health()}`)
        animal:set_sick(false)
        assert(not animal:is_sick() and animal:health() == 1, `cured at {animal:health()}`)
        for _, need in { 'happiness', 'hunger', 'health' } do
            local set = animal[`set_{need}`]
            for _, value in { 0, 1, 0.75 } do
                set(animal, value)
                near(animal[need](animal), value, need)
            end
            raises('a ratio is 0 to 1', set, animal, 1.5)
            raises('a ratio is 0 to 1', set, animal, -0.1)
            raises('a ratio is 0 to 1', set, animal, 0 / 0)
        end
        animal:set_hunger(0.25)
        raises('is for guest', guest.set_thirst, animal, 0.5)",
    );
    check(
        failures,
        "a guest's needs",
        "for need, value in { happiness = 0.9, hunger = 0.2, thirst = 0.3, bathroom = 0.1, energy = 0.8 } do
            guest[`set_{need}`](guest, value)
            near(guest[need](guest), value, need)
            raises('a ratio is 0 to 1', guest[`set_{need}`], guest, 2)
        end
        raises('is for animal', animal.set_health, guest, 0.5)
        assert(not leaver:is_leaving())
        leaver:leave()
        assert(leaver:is_leaving())",
    );
    check(
        failures,
        "a building's price",
        "local t = building:type()
        local low, high = t:get('low_cost'), t:get('high_cost')
        building:set_price(-5)
        assert(building:price() == math.max(0, low), `{building:price()} for -5, lowest {low}`)
        building:set_price(1e9)
        assert(building:price() <= math.max(high, low) and building:price() >= low, `{building:price()} for 1e9, highest {high}`)
        price = math.clamp(math.floor(low) + 1, low, math.max(high, low))
        building:set_price(price)
        assert(building:price() == price, `{building:price()}, not {price}`)
        raises('a price is a number', building.set_price, building, 0 / 0)
        raises('a price is a number', building.set_price, building, 1e39)
        raises('is for building', building.set_price, animal, 1)",
    );
}

/// `Fence:set_condition`, and `Exhibit:fences` held to what the game counts towards each exhibit's deterioration.
fn check_fences(failures: &mut Vec<String>) {
    check(
        failures,
        "a fence's condition",
        "local life = fence:type():get('life')
        local half = math.round(life / 2) / life
        fence:set_condition(0.5)
        near(fence:condition(), half, 'condition')
        fence:set_condition(0)
        assert(fence:is_broken() and fence:condition() == 0)
        fence:set_condition(0.5)
        assert(not fence:is_broken(), 'not repaired')
        near(fence:condition(), half, 'repaired condition')
        fence:set_condition(1)
        assert(fence:condition() == 1, `{fence:condition()}`)
        fence:set_condition(0.0001)
        assert(not fence:is_broken() and fence:condition() > 0, 'a fence with something left is not broken')
        fence:repair()
        raises('a ratio is 0 to 1', fence.set_condition, fence, 1.5)
        raises('is for fence', fence.set_condition, building, 1)
        local wall = zoo.entities('tank_wall')[1]
        assert(wall, 'the zoo has no tank wall')
        raises('does not wear', wall.set_condition, wall, 0.5)",
    );
    check(
        failures,
        "an exhibit's fences",
        "local fences = zoo.entities('fence')
        for _, f in fences do f:repair() end
        local exhibits = zoo.exhibits()
        local listed = {}
        for i, x in exhibits do
            listed[i] = x:fences()
            assert(x:deterioration() == 0, `{x:name()} is worn before any fence is`)
        end
        local counted, others, shared = 0, 0, 0
        for _, f in fences do
            local lists = 0
            for i in exhibits do
                if table.find(listed[i], f) then lists += 1 end
            end
            if (lists > 0 and counted < 60) or (lists == 0 and others < 20) then
                if pcall(f.set_condition, f, 0) then
                    if lists > 0 then counted += 1 else others += 1 end
                    if lists > 1 then shared += 1 end
                    for i, x in exhibits do
                        local expected = if table.find(listed[i], f) then 1 else 0
                        assert(x:deterioration() == expected, `{f} broken leaves {x:name()} at {x:deterioration()}, not {expected}`)
                    end
                    f:repair()
                end
            end
        end
        assert(counted > 10, `only {counted} fences of exhibits could be broken`)
        local t
        for _, f in home:fences() do
            t = f:type()
            if t:get('decayed_life') > 0 and pcall(f.set_condition, f, t:get('decayed_life') / t:get('life')) then
                assert(home:deterioration() == 0.5, `a worn fence leaves it at {home:deterioration()}`)
                f:repair()
                assert(home:deterioration() == 0)
                return
            end
        end
        error('no fence of the exhibit can be worn')",
    );
}

/// Fences, tanks, staff and visibility.
fn check_structures(failures: &mut Vec<String>) {
    check(
        failures,
        "a fence",
        "fence:break_down()
        assert(fence:is_broken() and fence:condition() == 0)
        fence:break_down()
        fence:repair()
        assert(not fence:is_broken() and fence:condition() == 1, `repaired to {fence:condition()}`)",
    );
    check(
        failures,
        "a tank",
        "local t = pool:tank()
        local was = t:height()
        height = if pcall(t.set_height, t, was + 1) then was + 1 else was - 1
        t:set_height(height)
        assert(t:height() == height, `{t:height()}, not {height}`)
        raises('high, not 1000', t.set_height, t, 1000)
        raises('high, not -1000', t.set_height, t, -1000)
        t:set_purity(0.5)
        near(t:purity(), 0.5, 'purity')
        raises('a ratio is 0 to 1', t.set_purity, t, 3)
        local drained = pcall(t.set_filled, t, false)
        assert(t:is_filled() == not drained)
        t:set_filled(true)
        assert(t:is_filled())",
    );
    check(
        failures,
        "a keeper",
        "keeper:unassign(home)
        assert(keeper:assign(home), 'not assigned')
        assert(keeper:assign(home) and table.find(keeper:assigned_exhibits(), home))
        keeper:unassign(home)
        assert(not table.find(keeper:assigned_exhibits(), home))
        keeper:assign(home)
        raises('is for keeper', keeper.assign, animal, home)
        raises('is for keeper', keeper.fire, animal)",
    );
    check(
        failures,
        "visibility",
        "building:set_visible(false)
        assert(not building:is_visible())
        building:set_visible(true)
        assert(building:is_visible())
        hidden = zoo.entities('scenery')[1]
        hidden:set_visible(false)
        assert(not hidden:is_visible())",
    );
}

/// Moving and turning entities of each kind.
fn check_placement(failures: &mut Vec<String>) {
    check(
        failures,
        "moving scenery",
        "local function neighbours(e, reach)
            local from, found = e:tile(), {}
            for dx = -reach, reach do
                for dy = -reach, reach do
                    if dx ~= 0 or dy ~= 0 then table.insert(found, { x = from.x + dx, y = from.y + dy }) end
                end
            end
            return found
        end
        local function moved(e, reach)
            for _, tile in neighbours(e, reach) do
                if e:move_to(tile) then
                    local now = e:tile()
                    assert(now.x == tile.x and now.y == tile.y, `{e} is at {now.x},{now.y}, not {tile.x},{tile.y}`)
                    return now
                end
            end
        end
        near_tiles = neighbours
        local count = #zoo.entities()
        for _, e in zoo.entities('scenery') do
            local was = e:tile()
            assert(e:move_to(was), 'its own tile')
            if moved(e, 3) then mover = e break end
        end
        assert(mover, 'no scenery could be moved')
        mover_tile = mover:tile()
        assert(not mover:move_to({ x = -1, y = -1 }))
        assert(#zoo.entities() == count and table.find(zoo.entity_at(mover_tile), mover))
        local occupied = 0
        for _, other in zoo.entities('building') do
            if not mover:move_to(other:tile()) then occupied += 1 end
            assert(table.find(zoo.entity_at(mover:tile()), mover))
            if occupied > 0 then break end
        end
        assert(occupied > 0, 'scenery moved onto a building')
        assert(mover:move_to(mover_tile))",
    );
    check(
        failures,
        "moving units",
        "local function moved(e, reach)
            for _, tile in near_tiles(e, reach) do
                if e:move_to(tile) then
                    local now = e:tile()
                    assert(now.x == tile.x and now.y == tile.y, `{e} is at {now.x},{now.y}, not {tile.x},{tile.y}`)
                    return true
                end
            end
            return false
        end
        assert(moved(animal, 2), 'the animal could not be moved')
        assert(animal:exhibit() == home, 'the animal left its exhibit')
        assert(moved(guest, 4), 'the guest could not be moved')
        assert(moved(keeper, 4), 'the keeper could not be moved')
        keeper:set_rotation(3)
        assert(keeper:rotation() == 3)
        raises('a rotation is 0 to 7', keeper.set_rotation, keeper, 8)",
    );
    check(
        failures,
        "turning",
        "for _, e in zoo.entities('building') do
            local was = e:rotation()
            local turned = (was + 2) % 8
            if pcall(e.set_rotation, e, turned) then
                assert(e:rotation() == turned and e:exists(), `turned to {e:rotation()}`)
                turner, rotation = e, turned
                break
            end
            assert(e:rotation() == was)
        end
        assert(turner, 'no building could be turned')
        raises('faces 0, 2, 4 or 6', turner.set_rotation, turner, 1)
        raises('cannot be moved', fence.set_rotation, fence, 2)
        raises('cannot be moved', fence.move_to, fence, fence:tile())
        local path = zoo.entities('path')[1]
        raises('cannot be moved', path.move_to, path, path:tile())",
    );
}

/// Entity types and items: reading back, refusals and giving items.
fn check_types_and_items(failures: &mut Vec<String>) {
    check(
        failures,
        "an animal type",
        "local t = animal:type()
        local was = t:get('attractiveness')
        local total = home:attractiveness()
        t:set('attractiveness', was + 7)
        assert(t:get('attractiveness') == was + 7 and home:attractiveness() > total)
        t:set('attractiveness', was)
        assert(home:attractiveness() == total)
        for _, key in { 'footprintx', 'zt_type', 'name_id', 'is_transient', 'elements', 'box_footprint' } do
            raises('cannot be written', t.set, t, key, t:get(key))
        end
        raises('has no property', t.set, t, 'no_such_property', 1)
        raises('expected a whole number', t.set, t, 'attractiveness', 'much')
        raises('expected a boolean', t.set, t, 'movable', 1)
        local animals = t:get('compatible_animals')
        t:set('compatible_animals', { [901] = 4, [7] = -2 })
        local now = t:get('compatible_animals')
        assert(now[901] == 4 and now[7] == -2, 'the map was not replaced')
        t:set('compatible_animals', {})
        assert(next(t:get('compatible_animals')) == nil)
        t:set('compatible_animals', animals)
        for key, value in animals do assert(t:get('compatible_animals')[key] == value) end
        local prey = t:get('prey')
        t:set('prey', { 5, 6, 7 })
        assert(#t:get('prey') == 3 and t:get('prey')[3] == 7)
        t:set('prey', prey)
        assert(#t:get('prey') == #prey)",
    );
    check(
        failures,
        "values the game cannot take",
        "local t = animal:type()
        for _, pair in { { 'happiness_min', 'happiness_max' }, { 'hunger_max', 'hunger_min' }, { 'max_hits', 'health_min' } } do
            local was = t:get(pair[1])
            raises('divides by', t.set, t, pair[1], t:get(pair[2]))
            assert(t:get(pair[1]) == was)
        end
        raises('it is 0 to 32', t.set, t, 'offspring', 1000000)
        raises('it is 0 to 64', t.set, t, 'avoid_edges', 1000000)
        raises('it is 0 to 64', building:type().set, building:type(), 'use_anim_count', -1)
        raises('cannot be 0', fence:type().set, fence:type(), 'life', 0)
        raises('cannot be 0', guest:type().set, guest:type(), 'max_energy', 0)
        -- The limits admit what the game itself ships.
        local most = { avoid_edges = 64, offspring = 32, crowd_radius = 64, use_anim_count = 64 }
        for _, t in zoo.types() do
            if t:class() ~= 'item' then
                for key, limit in most do
                    local ok, value = pcall(t.get, t, key)
                    assert(not ok or (value >= 0 and value <= limit), `{t} {key} is {value}`)
                end
            end
        end",
    );
    check(
        failures,
        "availability",
        "local t = building:type()
        t:set_available(false)
        assert(not t:is_available())
        t:set_available(true)
        assert(t:is_available())",
    );
    check(
        failures,
        "item types",
        "local items = zoo.types('item')
        assert(#items > 5, `{#items} items`)
        for _, item in items do
            assert(item:class() == 'item' and item:subtype_name() == '' and item:name() ~= nil and item:is_available())
            assert(zoo.find_type('item', item:type_name()) == item)
            assert(#item:entities() == 0 and not item:has_tag('no.such.tag'))
            assert(type(item:get('hunger_delta')) == 'number' and type(item:get('consume_now')) == 'boolean')
            assert(type(item:get('icon')) == 'string')
        end
        local item = items[1]
        local delta, consume = item:get('hunger_delta'), item:get('consume_now')
        item:set('hunger_delta', delta + 3)
        item:set('consume_now', not consume)
        assert(item:get('hunger_delta') == delta + 3 and item:get('consume_now') == not consume)
        item:set('hunger_delta', delta)
        item:set('consume_now', consume)
        raises('cannot be written', item.set, item, 'name_id', 1)
        raises('cannot be written', item.set, item, 'icon', 'x')
        raises('always available', item.set_available, item, false)",
    );
    check(
        failures,
        "giving items",
        "local sold = {}
        for _, t in zoo.types('building') do
            for _, name in t:get('sells') do sold[name] = true end
        end
        local given, carried = 0, 0
        for name in sold do
            local item = zoo.find_type('item', name)
            if item and guest:give_item(item) then
                given += 1
                if table.find(guest:items(), name) then carried += 1 end
            end
        end
        assert(given > 3 and carried > 0, `{given} items given, {carried} carried`)
        raises('is not an item', guest.give_item, guest, building:type())",
    );
}

/// What a save keeps of the changes, as a line a script can compare.
const SAVED_STATE: &str = "local t = pool:tank()
    local assigned = #keeper:assigned_exhibits()
    local at = mover:tile()
    return `{building:price()} {hidden:is_visible()} {turner:rotation()} {at.x},{at.y} {t:height()} {t:is_filled()} {assigned} {fence:is_broken()}`";

fn saved_state(failures: &mut Vec<String>) -> String {
    execute_within(SAVED_STATE, Duration::from_secs(60)).unwrap_or_else(|e| {
        failures.push(format!("reading the changes: {e}"));
        String::new()
    })
}

/// Orders an animal across its exhibit. The order is a random walk's goal, which the animal's own AI may replace before it
/// has left its tile, so it is given again whenever that happens.
fn check_walk(failures: &mut Vec<String>) {
    check(
        failures,
        "ordering a walk",
        "animal:set_health(1) animal:set_hunger(0)
        function order_walk()
            local start, goal, far = animal:tile(), nil, 0
            for _, t in home:tiles() do
                local reach = math.max(math.abs(t.x - start.x), math.abs(t.y - start.y))
                if reach > far and reach <= 5 and animal:walk_to(t) then far, goal = reach, t end
            end
            assert(goal and animal:walk_to(goal), 'no tile in the exhibit to walk to')
            function walk_away(t) return math.max(math.abs(t.x - goal.x), math.abs(t.y - goal.y)) end
            walk_far, orders = far, orders + 1
        end
        walked, orders = false, 0
        order_walk()",
    );
    for _ in 0..80 {
        simulate(250);
        check(
            failures,
            "watching the walk",
            "walked = animal:goal() == 'random' and walk_away(animal:tile()) < walk_far
            if not walked and animal:goal() ~= 'random' then order_walk() end",
        );
        if execute_within("return walked", Duration::from_secs(60)).as_deref() == Ok("true") {
            break;
        }
    }
    check(failures, "the walk", "assert(walked, `the animal came no closer, after {orders} orders`)");
}

/// The changes a day of the simulation leaves, then what a save and load keeps.
fn check_persistence(failures: &mut Vec<String>) {
    check(
        failures,
        "before a day",
        "fence:break_down()
        animal:set_happiness(0.9) animal:set_health(1) animal:set_hunger(0.9)
        guest:set_thirst(0.5) guest:set_bathroom(0.05)
        local from = walker:tile()
        for _, path in zoo.entities('path') do
            local to = path:tile()
            local away = math.max(math.abs(to.x - from.x), math.abs(to.y - from.y))
            if away >= 3 and away <= 6 and walker:walk_to(to) then goal = to break end
        end
        assert(goal, 'no path to walk to')
        assert(walker:goal() == 'random')
        assert(not walker:walk_to({ x = -1, y = -1 }))
        for _, f in home:fences() do
            if f ~= fence and pcall(f.set_condition, f, 0.6) then worn = f break end
        end
        assert(worn, 'no fence of the exhibit can be worn')
        worn_to = worn:condition()",
    );
    let before = saved_state(failures);
    // The game moves needs as it goes, so only that it does not recompute them is checked, shortly after writing them.
    simulate(TICK_MS * 4);
    check(
        failures,
        "needs shortly after",
        "for what, value in { happiness = animal:happiness(), health = animal:health(), hunger = animal:hunger() } do
            assert(math.abs(value - (if what == 'health' then 1 else 0.9)) <= 0.05, `{what} became {value}`)
        end
        -- The guest's own checks may have added a step or two.
        assert(guest:thirst() >= 0.49 and guest:thirst() <= 0.8, `thirst became {guest:thirst()}`)
        assert(guest:bathroom() <= 0.35, `bathroom became {guest:bathroom()}`)",
    );
    simulate(DAY_MS);
    check(failures, "after a day", "assert(not leaver:exists() or leaver:is_leaving(), 'the guest changed their mind')
        assert(worn:condition() <= worn_to or worn:condition() == 1, `the fence went from {worn_to} to {worn:condition()}`)");
    let after = saved_state(failures);
    // A maintenance worker may have repaired the fence.
    let without_fence = |state: &str| state.rsplit_once(' ').map(|(rest, _)| rest.to_string());
    if without_fence(&before) != without_fence(&after) {
        failures.push(format!("a day changed {before} to {after}"));
    }
    check(
        failures,
        "before saving",
        "for _, a in zoo.animals() do
            if a ~= animal and not a:is_dying() then ill = a break end
        end
        ill:set_sick(true)
        pool:tank():set_purity(0.25)
        guest:leave()
        needs = { animal:happiness(), animal:hunger(), animal:health(), guest:thirst(), guest:hunger() }
        assigned_name = home:name()
        worn:set_condition(0.6)
        worn_to = worn:condition()
        ids = {}
        for _, name in { 'animal', 'guest', 'keeper', 'building', 'mover', 'turner', 'hidden', 'fence', 'ill', 'worn' } do
            ids[name] = _G[name]:id()
        end",
    );
    let path = std::env::temp_dir().join("openzt-scripting-changes.zoo");
    let reloaded = save_zoo_file(&path).and_then(|_| load_zoo_file(&path));
    let _ = std::fs::remove_file(&path);
    if let Err(e) = reloaded {
        failures.push(format!("saving and loading: {e}"));
    }
    set_running(1);
    check(
        failures,
        "the handles after loading",
        "for name, id in ids do
            assert(not _G[name]:exists(), `{name} from before the load still exists`)
            _G[name] = zoo.entity(id)
            assert(_G[name], `{name} {id} is gone`)
        end
        for _, x in zoo.exhibits() do if x:tank() then pool = x break end end",
    );
    let loaded = saved_state(failures);
    if after != loaded {
        failures.push(format!("saving and loading changed {after} to {loaded}"));
    }
    check(
        failures,
        "needs after loading",
        "local now = { animal:happiness(), animal:hunger(), animal:health(), guest:thirst(), guest:hunger() }
        for i, value in needs do near(now[i], value, `need {i}`) end
        assert(ill:is_sick() and ill:health() == 0, `the sick animal is at {ill:health()}`)
        near(pool:tank():purity(), 0.25, 'purity')
        assert(guest:is_leaving(), 'the guest forgot they were leaving')
        assert(keeper:assigned_exhibits()[1]:name() == assigned_name)
        assert(worn:condition() == worn_to, `the fence is at {worn:condition()}, not {worn_to}`)
        home = animal:exhibit()",
    );
}

/// Deaths, deletions and dismissals.
fn check_removal(failures: &mut Vec<String>) {
    check(
        failures,
        "killing an animal",
        "dead = zoo.animals()[1]
        dead:kill()
        dead:kill()
        assert(not dead:exists() or dead:is_dying())",
    );
    // A large animal's `bDie` outlasts a day.
    simulate(2 * DAY_MS);
    check(failures, "the animal once dead", "assert(not dead:exists(), 'it lives')");
    check(
        failures,
        "removing entities",
        "local count = #zoo.entities()
        for _, e in { mover, turner, zoo.animals()[1], zoo.guests()[1], keeper } do
            local id = e:id()
            local class, before = e:class(), zoo.cash.balance()
            if e == keeper then e:fire() else e:remove() end
            -- A building's users pay as they are turned out of it, as when the player removes it.
            assert(class == 'building' or zoo.cash.balance() == before, `removing a {class} moved {zoo.cash.balance() - before}`)
            assert(not e:exists() and zoo.entity(id) == nil, `{id} is still there`)
            raises('no longer exists', e.remove, e)
        end
        assert(#zoo.entities() <= count - 5)",
    );
    simulate(500);
    check(
        failures,
        "removing a fence",
        "local gone = zoo.entities('fence')
        for _, f in gone do
            if f:exhibit() then
                f:remove()
                assert(not f:exists())
                break
            end
        end",
    );
    simulate(500);
}

/// Places an entity of some type of `class` on `tile`, or on the nearest one around it that takes one.
fn spawn_near(class: &'static str, tile: u32) -> bool {
    let Some(map) = world_map() else { return false };
    let [x, y]: [i32; 2] = get_from_memory(tile + 0x34);
    let types = types_of_class(class);
    (0..=6).any(|reach: i32| {
        (-reach..=reach).any(|dx| {
            [reach - dx.abs(), dx.abs() - reach].into_iter().any(|dy| {
                let near = tile_at(map, x + dx, y + dy);
                near != 0 && types.iter().any(|&entity_type| spawn(entity_type, near).is_ok())
            })
        })
    })
}

/// Acting on the subject of an event from its handler.
fn check_handlers(failures: &mut Vec<String>, tile: u32) {
    reset_console();
    check(
        failures,
        "subscribing",
        "seen, what = {}, 'change'
        zoo.on('entity_added', function(e)
            local entity = e.entity
            if what == 'change' then
                entity:set_visible(false)
                if entity:class() == 'guest' then entity:set_hunger(0.5) entity:leave() end
                if entity:class() == 'animal' then entity:set_sick(true) entity:kill() end
                table.insert(seen, `changed {entity:class()} {entity:is_visible()}`)
            elseif what == 'remove' then
                entity:remove()
                table.insert(seen, `removed {entity:exists()}`)
            end
        end)
        zoo.on('entity_removed', function(e)
            table.insert(seen, `gone {zoo.entity(e.id) == nil}`)
            e.type:set_available(e.type:is_available())
        end)",
    );
    events::clear();
    for class in ["guest", "animal", "scenery"] {
        if !spawn_near(class, tile) {
            failures.push(format!("no {class} could be placed"));
        }
    }
    events::deliver_all();
    check(
        failures,
        "changes from a handler",
        "local all = table.concat(seen, '; ')
        for _, wanted in { 'changed guest false', 'changed animal false', 'changed scenery false' } do
            assert(string.find(all, wanted, 1, true), all)
        end
        seen, what = {}, 'remove'",
    );
    simulate(500);
    events::clear();
    if !spawn_near("scenery", tile) {
        failures.push("no scenery could be placed".to_string());
    }
    events::deliver_all();
    events::deliver_all();
    check(
        failures,
        "removal from a handler",
        "local all = table.concat(seen, '; ')
        assert(string.find(all, 'removed false; gone true', 1, true), all)",
    );
}

/// How often the tile's own occupants name `entity`: once for each slot it takes there.
fn times_on_tile(tile: u32, entity: u32) -> usize {
    let slots = (0..8).map(|slot| get_from_memory::<u32>(tile + 0x4 + slot * 4));
    slots.chain(list_values(tile)).filter(|&occupant| occupant == entity).count()
}

/// Puts down what the move tool holds on some tile near where it was. False when none takes it.
fn drop_held(map_view: u32, [x, y]: [i32; 2]) -> bool {
    let near = (1..=8).flat_map(|reach| (-reach..=reach).flat_map(move |dx| (-reach..=reach).map(move |dy| (x + dx, y + dy))));
    for (tile_x, tile_y) in near {
        let Ok(((screen_x, screen_y), _)) = tile_to_screen(map_view, tile_x, tile_y) else {
            continue;
        };
        // SAFETY: the map view is live, and this runs on the game thread.
        unsafe { HANDLE_MOUSE_MOVE.hooked()(map_view as *const u32, 0, screen_x, screen_y) };
        if temp_entity_valid(map_view) {
            unsafe {
                HANDLE_LEFT_BUTTON_DOWN.hooked()(map_view as *const u32, 1, screen_x, screen_y);
                HANDLE_LEFT_BUTTON_UP.hooked()(map_view as *const u32, 0, screen_x, screen_y);
            }
            return get_from_memory::<u8>(map_view + MAP_VIEW_MOVING) == 0;
        }
    }
    false
}

/// Picks up the first entity of `class` the move tool takes, tries the writers on it, then drops it or cancels the move.
fn check_held_entity(failures: &mut Vec<String>, class: &str, drop: bool) {
    // SAFETY: the game's map view, on the game thread.
    let map_view = unsafe { GET_MAPVIEW.hooked()() } as u32;
    let listed = execute_within(
        &format!(
            "local ids = {{}}
            for _, e in require('@openzt').entities('{class}') do
                -- Permanent scenery, such as the zoo entrance, is refused for its own reason.
                local ok, deletable = pcall(function() return e:type():get('deletable') end)
                if not ok or deletable then table.insert(ids, e:id()) end
            end
            return table.concat(ids, ',')"
        ),
        Duration::from_secs(60),
    );
    let picked = listed.iter().flat_map(|ids| ids.split(',')).filter_map(|id| id.parse::<i32>().ok()).find_map(|id| {
        let entity = globals().ztworldmgr().get_entity(id, false) as u32;
        // The game's buildings are not `movable`, which the move tool requires: the caller reloads the zoo.
        let made = execute_within(&format!("require('@openzt').entity({id}):type():set('movable', true)"), Duration::from_secs(60));
        if made.is_err() {
            return None;
        }
        // SAFETY: the entity is live and on the map.
        let tile = unsafe { get_tile(entity) };
        let position: [i32; 2] = get_from_memory(tile + 0x34);
        let times = times_on_tile(tile, entity);
        unsafe {
            SET_SELECTED_ENTITY_0.hooked()(map_view as *const u32, entity as *const u32, true);
            PICK_UP_SELECTED_ENTITY.hooked()(map_view as *const u32);
        }
        (get_from_memory::<u8>(map_view + MAP_VIEW_MOVING) != 0).then_some((id, entity, position, times))
    });
    let Some((id, entity, [x, y], times_before)) = picked else {
        failures.push(format!("the move tool took no {class}: {listed:?}"));
        return;
    };
    // Units walk, so only they are asked to.
    let walk = if class == "building" { String::new() } else { format!("raises('the player is moving', e.walk_to, e, {{ x = {x}, y = {y} }})") };
    check(
        failures,
        &format!("a held {class}"),
        &format!(
            "local e = zoo.entity({id})
            raises('the player is moving', e.move_to, e, {{ x = {x} + 1, y = {y} }})
            raises('the player is moving', e.set_rotation, e, (e:rotation() + 2) % 8)
            {walk}"
        ),
    );
    if drop {
        if !drop_held(map_view, [x, y]) {
            failures.push(format!("the held {class} could not be dropped"));
        }
    } else {
        // SAFETY: as above.
        unsafe { HANDLE_RIGHT_BUTTON_UP.hooked()(map_view as *const u32, 0, 0, 0) };
    }
    unsafe { SET_SELECTED_ENTITY_0.hooked()(map_view as *const u32, std::ptr::null(), true) };
    // SAFETY: the entity is live.
    let tile = unsafe { get_tile(entity) };
    let how = if drop { "dropping" } else { "cancelling" };
    let times = if tile == 0 { 0 } else { times_on_tile(tile, entity) };
    if get_from_memory::<u8>(map_view + MAP_VIEW_MOVING) != 0 || times != times_before {
        failures.push(format!("after {how} the {class} is on its tile {times} times, not {times_before}"));
    }
    check(
        failures,
        &format!("the {class} after {how}"),
        &format!("local e = zoo.entity({id}) assert(e:move_to(e:tile()))"),
    );
}

/// The writers which would put an entity back on the map raise while the player's move tool holds it.
pub(crate) fn run_scripting_held_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_HELD_LIVE";
    let mut failures = Vec::new();

    let was_running = set_running(1);
    reset_console();
    prepare_subjects(&mut failures);
    if failures.is_empty() {
        check_held_entity(&mut failures, "guest", true);
        check_held_entity(&mut failures, "building", false);
    }
    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    set_running(was_running);
    events::clear();
    reset_console();
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_scripting_changes_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_CHANGES_LIVE";
    let mut failures = Vec::new();

    let was_running = set_running(1);
    let accumulated = tick_accumulators().map(|address| (address, get_from_memory::<u32>(address)));
    reset_console();
    prepare_subjects(&mut failures);
    if failures.is_empty() {
        check_values(&mut failures);
        check_structures(&mut failures);
        check_fences(&mut failures);
        check_placement(&mut failures);
        check_types_and_items(&mut failures);
        check_walk(&mut failures);
        check_persistence(&mut failures);
        check_removal(&mut failures);
    }

    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    set_running(1);
    let path = globals()
        .ztworldmgr()
        .entity_array()
        .find(|&entity| entity != 0 && get_from_memory::<u32>(get_from_memory::<u32>(entity + 0x128)) == 0x0063_049c);
    match path {
        // SAFETY: the path is a live entity.
        Some(path) => check_handlers(&mut failures, unsafe { get_tile(path) }),
        None => failures.push("the reloaded zoo has no path".to_string()),
    }

    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    for (address, milliseconds) in accumulated {
        save_to_memory(address, milliseconds);
    }
    set_running(was_running);
    events::clear();
    reset_console();
    finish_test(test_name, failures, failure_log)
}
