//! Luau running inside the game, on the game thread.

use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use openzt_console::{Response, read_response, write_request};
use openzt_detour::generated::{
    bfworldmgr::{ADD_ENTITY, REMOVE_ENTITY},
    ztanimal::{GET_HAPPY_PCT as ANIMAL_HAPPY_PCT, GET_HEALTH_PCT as ANIMAL_HEALTH_PCT, GET_HUNGER_PCT as ANIMAL_HUNGER_PCT, GET_PREY_UNIT, GET_SELL_PRICE},
    ztapp::UPDATE_SIM,
    ztbuilding::{GET_LAST_MONTH_USERS, GET_THIS_MONTH_USERS, GET_TOTAL_USERS},
    ztfence::GET_DETERIORATION,
    zthabitat::{GET_ATTRACTIVENESS, GET_GATE_TILE_IN, GET_NUM_ANGRY_ANIMALS, GET_NUM_ANIMALS_0, GET_NUM_SICK_ANIMALS, GET_SIZE},
    zthabitatmgr::REMOVE_HABITAT_0,
    bfscenariomgr::ABORT_SCENARIO,
    ztguest::{GET_BATHROOM_PCT, GET_ENERGY_PCT, GET_HAPPY_PCT as GUEST_HAPPY_PCT, GET_HUNGER_PCT as GUEST_HUNGER_PCT, GET_THIRST_PCT},
    ztstaff::{ASSIGN_HABITAT, CLEAR_ASSIGNED_HABITATS, GET_MONTHLY_COST, REMOVE_ASSIGNED_HABITAT},
    zttankexhibit::{GET_TANK_HEIGHT, GET_WATER_LEVEL, GET_WATER_PURITY},
    ztunit::IS_DOING_SHOW,
};

use super::world_effects::{remove, spawn};
use crate::bfentity::geometry::get_tile;
use crate::command_console;
use crate::detour_toggles::set_enabled_count;
use crate::encoding_utils::decode_game_text;
use crate::globals::{get_module_base, globals};
use crate::lua_fn;
use crate::provenance::{SUBTYPE_NAME_OFFSET, TYPE_NAME_OFFSET};
use crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo;
use crate::mods::EntityExtension;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::sim_script::{load_zoo_file, save_zoo_file};
use crate::resource_manager::openzt_mods::extensions;
use crate::scripting::{events, execute_lua, execute_within, mod_scripts, property_names_by_type, reset_console, types_of_class};
use crate::string_registry::load_string_by_id;
use crate::type_setters::is_cast_class;
use crate::util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory};
use crate::vanilla_string::{c_string_bytes, object_bytes};
use crate::ztanimal::animal_offsets;
use crate::ztbuilding::building_offsets;
use crate::ztguest::guest_offsets;
use crate::zthabitatmgr::ZTHabitat;
use crate::ztworld::mgr::persistence_and_types::GAME_TYPE_LOADS;

/// The entity `test_readd_entity` takes out of the world and puts back.
static READDED: AtomicU32 = AtomicU32::new(0);

/// Takes [`READDED`] out of the world and puts it back, returning whether the world took both.
fn readd() -> bool {
    let world = globals().ztworldmgr_ptr() as *const u32;
    let entity = READDED.load(Ordering::Relaxed) as *const u32;
    low_byte_bool(unsafe { REMOVE_ENTITY.hooked()(world, entity, false) }) && low_byte_bool(unsafe { ADD_ENTITY.hooked()(world, entity) })
}

/// The events of a loaded zoo, raised by the world's and the finances' own ports and delivered by the console's hook.
pub(crate) fn run_scripting_events_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_EVENTS_LIVE";
    let mut failures = Vec::new();

    const SCENERY_TAG_RVA: u32 = 0x0023_8670;
    let world = globals().ztworldmgr();
    let scenery = (world.entity_array_start..world.entity_array_end).step_by(4).map(get_from_memory::<u32>).find(|&entity| {
        let entity_type: u32 = if entity == 0 { 0 } else { get_from_memory(entity + 0x128) };
        entity_type != 0 && is_cast_class(entity_type, SCENERY_TAG_RVA) && get_from_memory::<u8>(entity_type + 0x6d) == 0
    });
    let Some(scenery) = scenery else {
        return finish_test(test_name, vec!["the test zoo has no scenery".to_string()], failure_log);
    };
    let id: u32 = get_from_memory(scenery + 0x124);
    READDED.store(scenery, Ordering::Relaxed);
    lua_fn!("test_readd_entity", "Test: takes an entity out of the world and puts it back", "test_readd_entity()", || { Ok(readd()) });

    command_console::start_server(|| "127.0.0.1:0".to_string());
    command_console::zoo_console::init();
    let status = command_console::zoo_console::status();
    if status.is_empty() || !status.iter().all(|&(_, enabled)| enabled) {
        return finish_test(test_name, vec![format!("the hook is not installed: {status:?}")], failure_log);
    }
    // `updateSim` returns at once for an app that holds the simulation, so a tick only delivers and runs commands.
    let mut app = vec![0u32; 0x500 / 4];
    app[0x440 / 4] = 1;
    let tick = || unsafe { UPDATE_SIM.hooked()(app.as_ptr(), 0) };

    let game_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_8048);
    let running = |running: bool| save_to_memory(game_mgr + 4, u8::from(running));
    let was_running: u8 = get_from_memory(game_mgr + 4);
    let expect = |failures: &mut Vec<String>, list: &str, expected: &str, when: &str| {
        let got = execute_lua(&format!("return table.concat({list}, '; ')"));
        if got.as_deref() != Ok(expected) {
            failures.push(format!("{when}: {list} is {got:?}, expected {expected:?}"));
        }
    };

    running(true);
    events::clear();
    let subscribed = execute_lua(
        "local zoo = require('@openzt')
        seen, months, again = {}, {}, false
        zoo.on('entity_removed', function(e) table.insert(seen, `removed {e.id} {e.type:type_name()} {e.type:subtype_name()}`) end)
        zoo.on('entity_added', function(e)
            table.insert(seen, `added {e.entity:id()} {e.entity:exists()} {e.entity:type():type_name()}`)
            if again then
                again = false
                assert(test_readd_entity())
            end
        end)
        zoo.on('month_started', function(e) table.insert(months, `{e.date.year}-{e.date.month}-{e.date.day}`) end)",
    );
    // A mod of its own state, which a handler that exhausts its memory takes down.
    mod_scripts::queue(
        "live.events.hoarding",
        [(
            "scripts/main.luau",
            "require('@openzt').on('entity_added', function() kept = {} while true do kept[#kept + 1] = string.rep('x', 65536) .. #kept end end)".as_bytes(),
        )],
    );
    mod_scripts::run_queued_within(Duration::from_secs(60));

    let raised = execute_lua("assert(test_readd_entity())");
    if subscribed.is_err() || raised.is_err() {
        failures.push(format!("subscribing gave {subscribed:?} and the first removal {raised:?}"));
    }
    expect(&mut failures, "seen", "", "before a tick");
    tick();
    // The hoarding mod's handler can take the whole of the first tick's time.
    tick();
    let entity_type: u32 = get_from_memory(scenery + 0x128);
    let name = |offset| String::from_utf8_lossy(&object_bytes(entity_type + offset)).into_owned();
    // Fences, tank walls and tank filters have variants; other scenery is named by its subtype.
    const WITH_VARIANTS: [u32; 3] = [0x0063_034c, 0x0063_05ec, 0x0063_0694];
    let (kind, variant) = if WITH_VARIANTS.contains(&get_from_memory(entity_type)) {
        (name(TYPE_NAME_OFFSET), name(SUBTYPE_NAME_OFFSET))
    } else {
        (name(SUBTYPE_NAME_OFFSET), String::new())
    };
    let pair = format!("removed {id} {kind} {variant}; added {id} true {kind}");
    expect(&mut failures, "seen", &pair, "after a tick");
    let hoarder = mod_scripts::status("live.events.hoarding");
    if !hoarder.as_ref().is_some_and(|status| status.as_ref().is_err_and(|e| e.contains("memory"))) {
        failures.push(format!("the hoarding mod's status is {hoarder:?}"));
    }

    // An event a handler causes waits for the tick after.
    let caused = execute_lua("seen, again = {}, true assert(test_readd_entity())");
    if caused.is_err() {
        failures.push(format!("the second removal gave {caused:?}"));
    }
    tick();
    expect(&mut failures, "seen", &pair, "after the tick that caused events");
    tick();
    expect(&mut failures, "seen", &format!("{pair}; {pair}"), "after the next tick");

    // Nothing that happens while no game is running is an event.
    let _ = execute_lua("seen = {}");
    running(false);
    let readded = readd();
    running(true);
    tick();
    expect(&mut failures, "seen", "", "after changes with the game stopped");

    // Decoration is not reported.
    const AMBIENT_TYPE_RVA: u32 = 0x0023_8740;
    let world = globals().ztworldmgr();
    let ambient = (world.entity_array_start..world.entity_array_end).step_by(4).map(get_from_memory::<u32>).find(|&entity| {
        entity != 0 && is_cast_class(get_from_memory(entity + 0x128), AMBIENT_TYPE_RVA)
    });
    match ambient {
        Some(ambient) => {
            READDED.store(ambient, Ordering::Relaxed);
            if !readd() {
                failures.push("the ambient entity was not put back".to_string());
            }
            tick();
            expect(&mut failures, "seen", "", "after an ambient entity left and joined");
            READDED.store(scenery, Ordering::Relaxed);
        }
        None => failures.push("the test zoo has no ambient entity".to_string()),
    }

    // A month rolls over on the tick after the date passes into it.
    let game = globals().ztgamemgr();
    let date = game.date_bytes();
    let mut month_end = [0u8; 0x10];
    for (field, value) in [2001u16, 1, 3, 31, 23, 59, 59, 999].into_iter().enumerate() {
        month_end[field * 2..][..2].copy_from_slice(&value.to_le_bytes());
    }
    game.set_date_bytes(month_end);
    game.update_sim(1);
    game.update_sim(1);
    tick();
    expect(&mut failures, "months", "2001-2-1", "after the month rolled over");
    game.set_date_bytes(date);

    // Loading drops what was queued and raises nothing of its own.
    let _ = execute_lua("seen = {}");
    let queued = readd();
    running(true);
    let loaded = run_load_live_zoo(&mut None);
    running(true);
    tick();
    expect(&mut failures, "seen", "", "after loading a zoo");
    if !(readded && queued && loaded) {
        failures.push(format!("re-adding gave {readded} and {queued}, and reloading {loaded}"));
    }

    running(was_running != 0);
    events::clear();
    reset_console();
    // Not counted: a hook an earlier test also installed is listed twice.
    set_enabled_count(false, |module, _| module.ends_with("command_console::zoo_console"));
    let left_on = command_console::zoo_console::status();
    if left_on.iter().any(|&(_, enabled)| enabled) {
        failures.push(format!("the hook is still installed: {left_on:?}"));
    }

    finish_test(test_name, failures, failure_log)
}

/// The lookups, handles and zoo state of the API against the loaded test zoo, and a handle across save and load.
pub(crate) fn run_scripting_zoo_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_ZOO_LIVE";
    let mut failures = Vec::new();

    let game_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_8048);
    let was_running: u8 = get_from_memory(game_mgr + 4);
    save_to_memory(game_mgr + 4, 1u8);
    reset_console();

    let check = |failures: &mut Vec<String>, what: &str, code: &str| {
        if let Err(e) = execute_within(code, Duration::from_secs(300)) {
            failures.push(format!("{what}: {e}"));
        }
    };

    // What the API should list, counted from the game's own memory: everything but effects and decoration.
    const AMBIENT_TYPE_RVA: u32 = 0x0023_8740;
    let world = globals().ztworldmgr();
    let expected_entities = world
        .entity_array()
        .filter(|&entity| {
            let entity_type: u32 = if entity == 0 { 0 } else { get_from_memory(entity + 0x128) };
            entity_type != 0 && get_from_memory::<u8>(entity_type + 0x6d) == 0 && !is_cast_class(entity_type, AMBIENT_TYPE_RVA)
        })
        .count();
    let game = globals().ztgamemgr();
    let (year, month, day) = game.calendar_date();
    let species = globals().zthabitatmgr().get_num_species();
    let admission: f32 = get_from_memory(game_mgr + 0x10 + 0x1150);
    let max_guests: i32 = get_from_memory(game_mgr + 0x10 + 0x68);
    check(
        &mut failures,
        "the zoo's state",
        &format!(
            "local zoo = require('@openzt')
            assert(#zoo.entities() == {expected_entities}, `{{#zoo.entities()}} entities, not {expected_entities}`)
            assert(zoo.cash.balance() == {cash}, `balance {{zoo.cash.balance()}}`)
            local date = zoo.date()
            assert(date.year == {year} and date.month == {month} and date.day == {day})
            local status = zoo.status
            for _, rating in {{ 'rating', 'animal_rating', 'guest_rating' }} do
                assert(status[rating]() >= 0 and status[rating]() <= 1, rating)
            end
            assert(status.species_count() == {species})
            assert(status.max_guests() == {max_guests})
            assert(status.admission_price() == {admission})
            assert(status.animal_count() == #zoo.animals() and #zoo.animals() > 0, 'animals')
            assert(status.guest_count() == #zoo.guests(), 'guests')
            for _, count in {{ 'hungry', 'thirsty', 'tired', 'bathroom' }} do
                assert(status[count .. '_guest_count']() >= 0, count)
            end
            assert(zoo.is_paused() == false)
            assert(not pcall(function() status.rating = nil end) and not pcall(function() zoo.cash.balance = nil end))
            assert(not pcall(zoo.entities, 'ambient') and not pcall(zoo.types, 'nothing'))
            assert(zoo.entity(4294967) == nil and #zoo.entity_at({{ x = -1, y = -1 }}) == 0)
            assert(#zoo.types('item') > 0 and zoo.find_type('animal', 'no such kind') == nil)",
            cash = f64::from(game.cash()),
        ),
    );

    check(
        &mut failures,
        "every entity",
        "local zoo = require('@openzt')
        local seen, classes = {}, {}
        for i, e in zoo.entities() do
            assert(e:exists() and zoo.entity(e:id()) == e, `entity {e:id()} by id`)
            assert(not seen[e:id()], `entity {e:id()} is listed twice`)
            seen[e:id()] = true
            local class, entity_type = e:class(), e:type()
            classes[class] = (classes[class] or 0) + 1
            assert(entity_type:class() == class)
            assert(type(e:name()) == 'string' and type(e:height()) == 'number' and type(e:is_visible()) == 'boolean')
            assert(e:rotation() >= 0 and e:rotation() <= 7, `rotation {e:rotation()}`)
            assert(e:is_selected() == false or e == zoo.is_selected())
            if i % 25 == 0 or class == 'building' or class == 'animal' then
                local tile = e:tile()
                assert(table.find(zoo.entity_at(tile), e), `{class} {e:id()} is not at {tile.x},{tile.y}`)
            end
        end
        for _, list in { { 'animals', { 'animal' } }, { 'guests', { 'guest' } }, { 'buildings', { 'building' } },
            { 'staff', { 'keeper', 'maintenance_worker', 'tour_guide' } } } do
            local count = 0
            for _, class in list[2] do
                count += classes[class] or 0
                assert(#zoo.entities(class) == (classes[class] or 0), class)
            end
            assert(#zoo[list[1]]() == count, list[1])
        end",
    );

    let names = property_names_by_type();
    let property_count: usize = names.iter().map(|names| names.split(',').count()).sum();
    static PROPERTY_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
    *PROPERTY_NAMES.lock().unwrap() = names;
    lua_fn!("test_property_names", "Test: the property names of the nth type", "test_property_names(n)", |index: u32| {
        Ok(PROPERTY_NAMES.lock().unwrap().get(index as usize - 1).cloned().unwrap_or_default())
    });
    check(
        &mut failures,
        "every type and property",
        "local zoo = require('@openzt')
        local types = zoo.types()
        assert(#types > 100)
        for i, t in types do
            -- Items are records of their own, checked by SCRIPTING_CHANGES_LIVE.
            if t:class() == 'item' then continue end
            local label = `{t:class()} {t:type_name()}/{t:subtype_name()}`
            local count = 0
            for key in string.gmatch(test_property_names(i), '[^,]+') do
                local ok, e = pcall(t.get, t, key)
                assert(ok, `{label}.{key}: {e}`)
                count += 1
            end
            assert(count > 30, `{label} has {count} properties`)
            local zt_type, sub_type = t:get('zt_type'), t:get('zt_sub_type')
            local has_subtypes = t:type_name() == zt_type and t:subtype_name() == sub_type
            assert(has_subtypes or (t:subtype_name() == '' and t:type_name() == sub_type), label)
            assert(has_subtypes == (table.find({ 'animal', 'guest', 'keeper', 'maintenance_worker', 'tour_guide', 'vehicle', 'fence', 'tank_wall' }, t:class()) ~= nil
                or string.find(zt_type, 'filter', 1, true) ~= nil or sub_type == ''), `{label}: named from {zt_type}/{sub_type}`)
            assert(type(t:get('footprintx')) == 'number' and type(t:get('movable')) == 'boolean', label)
            assert(type(t:name()) == 'string' and type(t:is_available()) == 'boolean', label)
            assert(t:has_tag('no.such.tag') == false and t:attribute('no.such.attribute') == nil, label)
            assert(zoo.find_type(t:class(), t:type_name(), t:subtype_name()) == t, label)
            assert(not pcall(t.get, t, 'no_such_property') and not pcall(t.get, t, 'vtable'), label)
        end
        local animal = zoo.animals()[1]:type()
        assert(type(animal:get('box_footprint').x) == 'number')
        assert(animal:get('happiness_max') > animal:get('happiness_min'))
        assert(type(animal:get('compatible_terrain')) == 'table' and type(animal:get('elements')) == 'table')
        assert(animal:name() ~= '' and #animal:entities() > 0)
        for _, e in animal:entities() do assert(e:type() == animal) end
        assert(zoo.find_type('animal', animal:type_name()):type_name() == animal:type_name())",
    );

    // A tag a mod attaches to one of the zoo's types.
    let tagged = globals().ztworldmgr().entity_array().find(|&entity| entity != 0 && extensions::get_entity_base(entity).is_some_and(|base| base.starts_with("legacy.animals.")));
    match tagged {
        Some(entity) => {
            let base = extensions::get_entity_base(entity).expect("filtered on it");
            let _ = extensions::register_tag("test", "scripting.live", "live test", extensions::EntityScope::All);
            let extension = EntityExtension::new_test(base, vec!["scripting.live".to_string()], Default::default());
            match extensions::add_extension("test.scripting".to_string(), "scripting.live".to_string(), extension) {
                Ok(()) => check(
                    &mut failures,
                    "a tagged type",
                    &format!("assert(require('@openzt').entity({}):type():has_tag('scripting.live'))", get_from_memory::<u32>(entity + 0x124)),
                ),
                Err(e) => failures.push(format!("adding the extension: {e}")),
            }
        }
        None => failures.push("the test zoo has no animal".to_string()),
    }

    // A handle to an entity that has left the world.
    let scenery = globals().ztworldmgr().entity_array().find(|&entity| {
        let entity_type: u32 = if entity == 0 { 0 } else { get_from_memory(entity + 0x128) };
        entity_type != 0 && is_cast_class(entity_type, 0x0023_8670) && get_from_memory::<u8>(entity_type + 0x6d) == 0
    });
    if let Some(scenery) = scenery {
        let id: u32 = get_from_memory(scenery + 0x124);
        READDED.store(scenery, Ordering::Relaxed);
        check(&mut failures, "taking a handle", &format!("zoo = require('@openzt') stale = zoo.entity({id}) assert(stale:exists())"));
        let world = globals().ztworldmgr_ptr() as *const u32;
        let removed = low_byte_bool(unsafe { REMOVE_ENTITY.hooked()(world, scenery as *const u32, false) });
        check(
            &mut failures,
            "a stale handle",
            &format!(
                "assert(not stale:exists() and zoo.entity({id}) == nil)
                for _, method in {{ 'id', 'type', 'class', 'name', 'tile', 'rotation', 'height', 'is_visible', 'is_selected' }} do
                    local ok, e = pcall(stale[method], stale)
                    assert(not ok and string.find(tostring(e), 'no longer exists', 1, true), method)
                end"
            ),
        );
        let added = low_byte_bool(unsafe { ADD_ENTITY.hooked()(world, scenery as *const u32) });
        if !(removed && added) {
            failures.push(format!("removing gave {removed}, adding back {added}"));
        }
        check(&mut failures, "the handle once it is back", "assert(stale:exists())");
    } else {
        failures.push("the test zoo has no scenery".to_string());
    }

    // Loading makes the handles stale, even of the same save, and their IDs find the same entities again.
    check(
        &mut failures,
        "handles before saving",
        "zoo = require('@openzt')
        kept = {}
        for _, class in { 'animal', 'building', 'scenery', 'fence' } do
            local e = zoo.entities(class)[1]
            if e then
                local tile = e:tile()
                table.insert(kept, { handle = e, id = e:id(), type = e:type(), x = tile.x, y = tile.y, name = e:name() })
            end
        end
        assert(#kept >= 3, `only {#kept} classes in the test zoo`)",
    );
    let saved = std::env::temp_dir().join("openzt-scripting-handles.zoo");
    let reloaded = save_zoo_file(&saved).and_then(|_| load_zoo_file(&saved));
    let _ = std::fs::remove_file(&saved);
    if let Err(e) = reloaded {
        failures.push(format!("saving and loading: {e}"));
    }
    save_to_memory(game_mgr + 4, 1u8);
    check(
        &mut failures,
        "handles after loading",
        "for _, was in kept do
            local old = was.handle
            assert(not old:exists(), `{old} from before the load still exists`)
            local ok, err = pcall(old.id, old)
            assert(not ok and string.find(tostring(err), 'no longer exists', 1, true), `{ok} {err}`)
            local e = zoo.entity(was.id)
            assert(e and e ~= old, `entity {was.id} is gone`)
            local tile = e:tile()
            assert(e:type() == was.type and tile.x == was.x and tile.y == was.y and e:name() == was.name, `{e} is another entity`)
        end",
    );

    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    save_to_memory(game_mgr + 4, was_running);
    events::clear();
    reset_console();
    if property_count == 0 {
        failures.push("no type has properties".to_string());
    }

    finish_test(test_name, failures, failure_log)
}

/// The entities of `class`, as the API lists them.
fn listed(failures: &mut Vec<String>, class: &str) -> Vec<(u32, u32)> {
    let code = format!(
        "local ids = {{}}
        for _, e in require('@openzt').entities('{class}') do table.insert(ids, e:id()) end
        return table.concat(ids, ',')"
    );
    match execute_within(&code, Duration::from_secs(60)) {
        Ok(ids) => ids
            .split(',')
            .filter_map(|id| id.parse::<u32>().ok())
            .map(|id| (id, globals().ztworldmgr().get_entity(id as i32, false) as u32))
            .collect(),
        Err(e) => {
            failures.push(format!("listing {class}: {e}"));
            Vec::new()
        }
    }
}

/// Runs `code` with `e` the entity `id`, `zoo` the API and `raises(name, text)` asserting that a method errors.
fn check_entity(failures: &mut Vec<String>, what: &str, id: u32, code: &str) {
    let code = format!(
        "local zoo = require('@openzt')
        local e = zoo.entity({id}) or stale
        local function raises(name, text)
            local ok, err = pcall(e[name], e)
            assert(not ok and string.find(tostring(err), text, 1, true), `{{name}}: {{ok}} {{err}}`)
        end
        local function near(name, pct)
            local v = e[name](e)
            assert(v >= 0 and v <= 1 and math.abs(v * 100 - pct) <= 1, `{{name}} is {{v}}, the game has {{pct}}%`)
        end
        {code}"
    );
    // A broken method would fail on every entity of its class.
    if let Err(e) = execute_within(&code, Duration::from_secs(60))
        && failures.len() < 20
    {
        failures.push(format!("{what} {id}: {e}"));
    }
}

/// Writes `value` at `address`, runs `check`, and puts back what was there.
fn with_value<T: Copy>(address: u32, value: T, check: impl FnOnce()) {
    let was: T = get_from_memory(address);
    save_to_memory(address, value);
    check();
    save_to_memory(address, was);
}

/// Exhibits and tanks against the game's own getters and memory, and their handles across removal and loading.
pub(crate) fn run_scripting_exhibits_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_EXHIBITS_LIVE";
    let mut failures = Vec::new();

    let game_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_8048);
    let was_running: u8 = get_from_memory(game_mgr + 4);
    save_to_memory(game_mgr + 4, 1u8);
    reset_console();

    let check = |failures: &mut Vec<String>, what: &str, code: &str| {
        let code = format!("local zoo = require('@openzt')\n{code}");
        if let Err(e) = execute_within(&code, Duration::from_secs(300))
            && failures.len() < 20
        {
            failures.push(format!("{what}: {e}"));
        }
    };

    let habitats = || {
        let array = globals().zthabitatmgr().exhibit_array();
        (0..array.len())
            .map(|index| array.get_ptr(index))
            .filter(|&ptr| unsafe { ref_from_memory::<ZTHabitat>(ptr) }.unknown_flag_0x2c == 0)
            .collect::<Vec<u32>>()
    };
    let is_tank = |habitat: u32| unsafe { ref_from_memory::<ZTHabitat>(habitat) }.is_tank();
    let exhibits = habitats();
    let Some(tank_index) = exhibits.iter().position(|&habitat| is_tank(habitat)) else {
        return finish_test(test_name, vec!["the test zoo has no tank".to_string()], failure_log);
    };

    // Against the game's getters, once its own tallies are current.
    let check_exhibit = |failures: &mut Vec<String>, index: usize, habitat: u32, what: &str| {
        let pointer = habitat as *const u32;
        unsafe { ref_from_memory::<ZTHabitat>(habitat) }.set_dirty_characteristics();
        let (animals, angry, sick, attractiveness, size, gate) = unsafe {
            (
                GET_NUM_ANIMALS_0.vanilla()(pointer, false),
                GET_NUM_ANGRY_ANIMALS.vanilla()(pointer, false),
                GET_NUM_SICK_ANIMALS.vanilla()(pointer, false),
                GET_ATTRACTIVENESS.vanilla()(pointer),
                GET_SIZE.vanilla()(pointer, false),
                GET_GATE_TILE_IN.vanilla()(pointer) as u32,
            )
        };
        let data = unsafe { ref_from_memory::<ZTHabitat>(habitat) };
        let name = decode_game_text(&data.exhibit_name.bytes());
        let entrance = if gate == 0 {
            "assert(not pcall(x.entrance, x))".to_string()
        } else {
            let [x, y]: [i32; 2] = get_from_memory(gate + 0x34);
            format!("local gate = x:entrance() assert(gate.x == {x} and gate.y == {y}, `entrance {{gate.x}},{{gate.y}}`)")
        };
        let tank = if is_tank(habitat) {
            let (height, level, purity) = unsafe { (GET_TANK_HEIGHT.vanilla()(pointer), GET_WATER_LEVEL.vanilla()(pointer), GET_WATER_PURITY.vanilla()(pointer)) };
            let max_purity: i32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_af00);
            let water = if get_from_memory::<i32>(habitat + 0x18c) == 0 { "fresh" } else { "salt" };
            format!(
                "local t = x:tank()
                assert(t:height() == {height} and t:water_level() == {level}, `tank {{t:height()}} {{t:water_level()}}`)
                assert(t:is_filled() == {filled} and t:water() == '{water}')
                assert(math.abs(t:purity() * {max_purity} - {purity}) < 0.001, `purity {{t:purity()}}`)
                assert(t == x:tank())",
                filled = get_from_memory::<u8>(habitat + 0x198) != 0,
                purity = purity as i32,
            )
        } else {
            "assert(x:tank() == nil)".to_string()
        };
        check(
            failures,
            what,
            &format!(
                "local x = zoo.exhibits()[{number}]
                assert(x:exists() and x == zoo.exhibits()[{number}])
                assert(x:name() == {name:?}, `name {{x:name()}}`)
                assert(#x:tiles() == {size}, `{{#x:tiles()}} tiles`)
                assert(#x:animals() == {animals}, `{{#x:animals()}} animals`)
                assert(x:angry_animal_count() == {angry} and x:sick_animal_count() == {sick})
                assert(x:hungry_animal_count() == {hungry}, `{{x:hungry_animal_count()}} hungry`)
                assert(x:attractiveness() == {attractiveness}, `attractiveness {{x:attractiveness()}}`)
                local total, kinds = 0, {{}}
                for _, a in x:animals() do
                    total += a:happiness()
                    kinds[a:type():type_name()] = true
                end
                assert(math.abs(x:average_happiness() - total / math.max(1, #x:animals())) < 1e-9)
                for _, species in x:species() do
                    assert(kinds[species], species)
                    kinds[species] = nil
                end
                assert(next(kinds) == nil, 'a species is missing')
                assert(x:deterioration() == {deterioration} / 2)
                assert(x:total_donations() == {total_donations} and x:donations_this_month() == {this_month})
                assert(x:donations_last_month() == {last_month} and x:total_upkeep() == {upkeep})
                {entrance}
                {tank}",
                number = index + 1,
                hungry = data.hungry_count,
                deterioration = data.deterioration,
                total_donations = f64::from(data.total_donations),
                this_month = f64::from(data.current_donations),
                last_month = f64::from(data.last_donations),
                upkeep = f64::from(data.total_upkeep),
            ),
        );
    };
    check(&mut failures, "the count", &format!("assert(#zoo.exhibits() == {})", exhibits.len()));
    for (index, &habitat) in exhibits.iter().enumerate() {
        check_exhibit(&mut failures, index, habitat, "an exhibit");
    }

    // Who is in which exhibit, both ways.
    check(
        &mut failures,
        "membership",
        "local owner, inside = {}, 0
        for _, x in zoo.exhibits() do
            for _, t in x:tiles() do owner[`{t.x},{t.y}`] = x end
        end
        for _, e in zoo.entities() do
            local ok, t = pcall(e.tile, e)
            local expected = if ok then owner[`{t.x},{t.y}`] else nil
            assert(e:exhibit() == expected, `{e:class()} {e:id()} is in {e:exhibit()}, not {expected}`)
            inside += if expected then 1 else 0
        end
        assert(inside > 0, 'no entity is in an exhibit')
        local animals = 0
        for _, x in zoo.exhibits() do
            for list, class in { animals = 'animal', scenery = 'scenery', buildings = 'building' } do
                local wanted = 0
                for _, e in zoo.entities(class) do
                    if e:exhibit() == x then wanted += 1 end
                end
                local got = x[list](x)
                assert(#got == wanted, `{x} has {#got} of {wanted} {list}`)
                for _, e in got do assert(e:class() == class and e:exhibit() == x, list) end
            end
            animals += #x:animals()
        end
        assert(animals > 0, 'no exhibit holds an animal')",
    );

    // Values the zoo as saved may not show: each set, read back and put back.
    let tank = exhibits[tank_index];
    let other_water = i32::from(get_from_memory::<i32>(tank + 0x18c) == 0);
    with_value(tank + 0x134, 1u32, || {
        with_value(tank + 0xfc, 12.5f32, || {
            with_value(tank + 0x100, 25.0f32, || {
                with_value(tank + 0x104, 50.0f32, || {
                    with_value(tank + 0x110, 75.0f32, || {
                        with_value(tank + 0x1a8, 25i32, || {
                            with_value(tank + 0x18c, other_water, || {
                                check_exhibit(&mut failures, tank_index, tank, "a changed tank");
                            });
                        });
                    });
                });
            });
        });
    });
    let with_animal = exhibits.iter().enumerate().find_map(|(index, &habitat)| {
        let animal = listed_in_exhibit(&mut failures, index);
        (animal != 0).then_some((index, habitat, animal))
    });
    match with_animal {
        Some((index, habitat, animal)) => with_value(animal + animal_offsets::ANGRY, 1u8, || {
            with_value(animal + animal_offsets::SICK, 1u8, || check_exhibit(&mut failures, index, habitat, "an angry, sick animal"));
        }),
        None => failures.push("no exhibit holds an animal".to_string()),
    }

    // A keeper's assignments, seen from both sides.
    let path = listed(&mut failures, "path").first().map_or(0, |&(_, path)| unsafe { get_tile(path) });
    if listed(&mut failures, "keeper").is_empty() && !types_of_class("keeper").into_iter().any(|keeper| spawn(keeper, path).is_ok()) {
        failures.push("the zoo has no keeper and none could be placed".to_string());
    }
    if let Some(&(id, keeper)) = listed(&mut failures, "keeper").first() {
        let (keeper, habitat) = (keeper as *const u32, exhibits[tank_index] as *const u32);
        unsafe {
            CLEAR_ASSIGNED_HABITATS.hooked()(keeper);
            ASSIGN_HABITAT.hooked()(keeper, habitat);
        }
        let number = tank_index + 1;
        check(
            &mut failures,
            "an assigned keeper",
            &format!(
                "local k, x = zoo.entity({id}), zoo.exhibits()[{number}]
                local assigned = k:assigned_exhibits()
                assert(#assigned == 1 and assigned[1] == x)
                assert(table.find(x:keepers(), k))
                for _, other in zoo.exhibits() do
                    for _, keeper in other:keepers() do
                        assert(keeper:class() == 'keeper' and table.find(keeper:assigned_exhibits(), other))
                    end
                end
                assert(not pcall(function() zoo.animals()[1]:assigned_exhibits() end))"
            ),
        );
        unsafe { REMOVE_ASSIGNED_HABITAT.hooked()(keeper, habitat) };
        check(
            &mut failures,
            "an unassigned keeper",
            &format!("local k = zoo.entity({id}) assert(#k:assigned_exhibits() == 0 and not table.find(zoo.exhibits()[{number}]:keepers(), k))"),
        );
    }

    // Loading rebuilds the exhibits, so handles taken before are stale and never name another.
    check(&mut failures, "handles before saving", "kept = zoo.exhibits()");
    let saved = std::env::temp_dir().join("openzt-scripting-exhibits.zoo");
    let reloaded = save_zoo_file(&saved).and_then(|_| load_zoo_file(&saved));
    let _ = std::fs::remove_file(&saved);
    if let Err(e) = reloaded {
        failures.push(format!("saving and loading: {e}"));
    }
    save_to_memory(game_mgr + 4, 1u8);
    check(
        &mut failures,
        "handles after loading",
        "assert(#zoo.exhibits() == #kept)
        for _, x in kept do assert(not x:exists(), `{x} still exists`) end
        for _, x in zoo.exhibits() do assert(not table.find(kept, x), `{x} was given out again`) end",
    );

    // A handle to an exhibit that is removed, and to its tank.
    match habitats().into_iter().enumerate().find(|&(_, habitat)| is_tank(habitat)) {
        Some((index, tank)) => {
            check(&mut failures, "taking handles", &format!("stale = zoo.exhibits()[{}] water = stale:tank()", index + 1));
            unsafe { REMOVE_HABITAT_0.hooked()(globals().zthabitatmgr_ptr() as *const u32, tank as *const i32) };
            check(
                &mut failures,
                "the stale handles",
                "assert(not stale:exists() and not table.find(zoo.exhibits(), stale))
                local function raises(of, name)
                    local ok, e = pcall(of[name], of)
                    assert(not ok and string.find(tostring(e), 'no longer exists', 1, true), `{name}: {ok} {e}`)
                end
                for _, name in { 'name', 'entrance', 'tiles', 'animals', 'species', 'scenery', 'buildings', 'keepers', 'average_happiness',
                    'angry_animal_count', 'sick_animal_count', 'hungry_animal_count', 'attractiveness', 'deterioration', 'total_donations',
                    'donations_this_month', 'donations_last_month', 'total_upkeep', 'tank' } do
                    raises(stale, name)
                end
                for _, name in { 'height', 'water_level', 'is_filled', 'water', 'purity' } do
                    raises(water, name)
                end",
            );
        }
        None => failures.push("the reloaded zoo has no tank".to_string()),
    }

    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    save_to_memory(game_mgr + 4, was_running);
    events::clear();
    reset_console();

    finish_test(test_name, failures, failure_log)
}

/// The address of the first animal of the `index`th exhibit the API lists, `0` when it holds none.
fn listed_in_exhibit(failures: &mut Vec<String>, index: usize) -> u32 {
    let code = format!("local a = require('@openzt').exhibits()[{}]:animals()[1] return if a then a:id() else 0", index + 1);
    match execute_within(&code, Duration::from_secs(60)) {
        Ok(id) => match id.parse::<i32>() {
            Ok(0) | Err(_) => 0,
            Ok(id) => globals().ztworldmgr().get_entity(id, false) as u32,
        },
        Err(e) => {
            failures.push(format!("the animals of exhibit {index}: {e}"));
            0
        }
    }
}

/// The unit, animal, guest, staff, building and fence methods against the game's own getters and memory.
pub(crate) fn run_scripting_units_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_UNITS_LIVE";
    let mut failures = Vec::new();

    let game_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_8048);
    let was_running: u8 = get_from_memory(game_mgr + 4);
    save_to_memory(game_mgr + 4, 1u8);
    reset_console();

    // Put on a path whatever the zoo lacks.
    let path = listed(&mut failures, "path").first().map_or(0, |&(_, path)| unsafe { get_tile(path) });
    if path == 0 {
        return finish_test(test_name, vec!["the test zoo has no path".to_string()], failure_log);
    }
    for class in ["animal", "guest", "keeper", "maintenance_worker", "tour_guide", "building", "fence"] {
        if listed(&mut failures, class).is_empty() && !types_of_class(class).into_iter().any(|entity_type| spawn(entity_type, path).is_ok()) {
            failures.push(format!("the zoo has no {class} and none could be placed"));
        }
    }
    let first = |failures: &mut Vec<String>, class: &str| listed(failures, class).first().copied().unwrap_or_default();
    let (animals, guests) = (listed(&mut failures, "animal"), listed(&mut failures, "guest"));
    let (animal_id, animal) = first(&mut failures, "animal");
    let (guest_id, guest) = first(&mut failures, "guest");
    let (keeper_id, keeper) = first(&mut failures, "keeper");
    let (building_id, building) = first(&mut failures, "building");
    let (fence_id, fence) = first(&mut failures, "fence");
    if !failures.is_empty() || [animal, guest, keeper, building, fence].contains(&0) {
        failures.push("the zoo lacks what the test needs".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let unit_checks = |unit: u32| {
        let pointer = unit as *const u32;
        let is_in_show = low_byte_bool(unsafe { IS_DOING_SHOW.vanilla()(pointer) });
        format!(
            "assert(e:goal() ~= 'unknown', `goal {{e:goal()}}`)
            assert(e:speed() == {speed} and e:is_moving() == {moving} and e:is_in_show() == {is_in_show})
            local target = e:target()
            assert(target == nil or target:exists())",
            speed = get_from_memory::<u32>(unit + 0x1f8),
            moving = get_from_memory::<u8>(unit + 0x20c) != 0,
        )
    };

    for &(id, animal) in &animals {
        let pointer = animal as *const u32;
        let [happiness, hunger, health] = unsafe {
            [ANIMAL_HAPPY_PCT.vanilla()(pointer), ANIMAL_HUNGER_PCT.vanilla()(pointer), ANIMAL_HEALTH_PCT.vanilla()(pointer)]
        }
        .map(|pct| pct.clamp(0, 100));
        let sell_price = f64::from(unsafe { GET_SELL_PRICE.vanilla()(pointer) });
        let prey = unsafe { GET_PREY_UNIT.vanilla()(pointer) } as u32;
        let prey = if prey == 0 { "nil".to_string() } else { format!("zoo.entity({})", get_from_memory::<u32>(prey + 0x124)) };
        let byte = |offset: u32| get_from_memory::<u8>(animal + offset) != 0;
        check_entity(
            &mut failures,
            "animal",
            id,
            &format!(
                "{unit}
                near('happiness', {happiness}) near('hunger', {hunger}) near('health', {health})
                assert(e:sell_price() == {sell_price}, `sell price {{e:sell_price()}}`)
                assert(e:prey() == {prey})
                assert(e:gender() == 'male' or e:gender() == 'female', e:gender())
                local variant = e:type():subtype_name()
                assert(e:is_young() == (string.sub(variant, 1, 1) == 'y') and (variant ~= 'm' or e:gender() == 'male') and (variant ~= 'f' or e:gender() == 'female'))
                assert(e:is_sick() == {sick} and e:is_escaped() == {escaped} and e:is_boxed() == {boxed} and e:is_egg() == {egg} and e:is_dying() == {dying})
                assert(type(e:is_sleeping()) == 'boolean')
                local mate = e:mate()
                assert(mate == nil or mate:class() == 'animal')
                raises('thirst', 'is for guest') raises('monthly_wage', 'is for keeper') raises('price', 'is for building') raises('is_broken', 'is for fence')",
                unit = unit_checks(animal),
                sick = byte(animal_offsets::SICK),
                escaped = byte(animal_offsets::CAPTURE_FLAG),
                boxed = byte(animal_offsets::BOXED),
                egg = byte(animal_offsets::EGG),
                dying = byte(animal_offsets::NOT_SELECTABLE),
            ),
        );
    }

    for &(id, guest) in &guests {
        let pointer = guest as i32;
        let [happiness, hunger, thirst, energy, bathroom] = unsafe {
            [
                GUEST_HAPPY_PCT.vanilla()(pointer),
                GUEST_HUNGER_PCT.vanilla()(pointer),
                GET_THIRST_PCT.vanilla()(pointer),
                GET_ENERGY_PCT.vanilla()(pointer),
                GET_BATHROOM_PCT.vanilla()(pointer),
            ]
        }
        .map(|pct| pct.clamp(0, 100));
        check_entity(
            &mut failures,
            "guest",
            id,
            &format!(
                "{unit}
                near('happiness', {happiness}) near('hunger', {hunger}) near('thirst', {thirst}) near('bathroom', {bathroom})
                near('energy', 100 - {energy})
                local favourite = e:favourite_species()
                assert(favourite == nil or zoo.find_type('animal', favourite), favourite)
                for _, species in e:seen_species() do assert(zoo.find_type('animal', species), species) end
                for _, item in e:items() do assert(type(item) == 'string' and item ~= '') end
                assert(type(e:is_leaving()) == 'boolean')
                raises('health', 'is for animal') raises('gender', 'is for animal') raises('total_income', 'is for building')",
                unit = unit_checks(guest),
            ),
        );
    }

    for class in ["keeper", "maintenance_worker", "tour_guide"] {
        for (id, staff) in listed(&mut failures, class) {
            let wage = f64::from(unsafe { GET_MONTHLY_COST.vanilla()(staff as *const u32) });
            check_entity(
                &mut failures,
                class,
                id,
                &format!(
                    "{unit}
                    assert(e:monthly_wage() == {wage} and e:monthly_wage() == e:type():get('monthly_cost'), `wage {{e:monthly_wage()}}`)
                    raises('happiness', 'is for animal')",
                    unit = unit_checks(staff),
                ),
            );
        }
    }

    for (id, building) in listed(&mut failures, "building") {
        let pointer = building as *const std::ffi::c_void;
        let [total, this_month, last_month] =
            unsafe { [GET_TOTAL_USERS.vanilla()(pointer), GET_THIS_MONTH_USERS.vanilla()(pointer), GET_LAST_MONTH_USERS.vanilla()(pointer)] };
        let money = |offset: u32| f64::from(get_from_memory::<f32>(building + offset));
        check_entity(
            &mut failures,
            "building",
            id,
            &format!(
                "assert(e:total_user_count() == {total} and e:user_count_this_month() == {this_month} and e:user_count_last_month() == {last_month})
                assert(e:price() == {price} and e:total_income() == {total_income} and e:income_this_month() == {this_income})
                assert(e:income_last_month() == {last_income} and e:total_upkeep() == {upkeep})
                local built = e:built_on()
                assert(built.year >= 2001 and built.month >= 1 and built.month <= 12 and built.day >= 1, `built {{built.year}}`)
                for _, user in e:users() do assert(user:exists() and user:speed() >= 0) end
                assert(e:upgrade_level() >= 0)
                raises('goal', 'is for animal, guest') raises('condition', 'is for fence')",
                price = money(building_offsets::PRICE),
                total_income = money(building_offsets::TOTAL_INCOME),
                this_income = money(building_offsets::THIS_MONTH_INCOME),
                last_income = money(building_offsets::LAST_MONTH_INCOME),
                upkeep = money(building_offsets::TOTAL_UPKEEP),
            ),
        );
    }

    const CONDITION: u32 = 0x160;
    const BROKEN: u32 = 0x164;
    for class in ["fence", "tank_wall"] {
        for (id, fence) in listed(&mut failures, class) {
            let pct = unsafe { GET_DETERIORATION.vanilla()(fence as *const std::ffi::c_void) };
            let broken = get_from_memory::<u8>(fence + BROKEN) != 0;
            // A type without a life has no percentage, and a fence that does not wear counts as whole.
            let expected = if broken { "assert(e:condition() == 0)".to_string() } else { format!("if e:type():get('life') > 0 then near('condition', {}) else assert(e:condition() == 1) end", pct.clamp(0, 100)) };
            check_entity(&mut failures, class, id, &format!("assert(e:is_broken() == {broken}) {expected} raises('speed', 'is for animal')"));
        }
    }

    // The goals against the game's own table of their names.
    const GOAL_NAMES_RVA: u32 = 0x0023_f134;
    const BASE_GOAL_NAMES_RVA: u32 = 0x0024_6240;
    for (table, ids) in [(BASE_GOAL_NAMES_RVA, 1..=2), (GOAL_NAMES_RVA, 100..=134)] {
        for goal in ids {
            let name = c_string_bytes(get_from_memory(get_module_base("zoo.exe") as u32 + table + goal * 4));
            let name = String::from_utf8_lossy(&name).into_owned();
            with_value(keeper + 0x170, goal, || {
                check_entity(&mut failures, "goal of", keeper_id, &format!("assert(string.gsub(e:goal(), '_', '') == '{name}', `goal {goal} is {{e:goal()}}`)"));
            });
        }
    }

    // What the zoo as saved may not show: each value set, read back and put back.
    for (offset, predicate) in [
        (animal_offsets::SICK, "is_sick"),
        (animal_offsets::CAPTURE_FLAG, "is_escaped"),
        (animal_offsets::BOXED, "is_boxed"),
        (animal_offsets::EGG, "is_egg"),
        (animal_offsets::NOT_SELECTABLE, "is_dying"),
    ] {
        for value in [1u8, 0] {
            with_value(animal + offset, value, || {
                check_entity(&mut failures, predicate, animal_id, &format!("assert(e:{predicate}() == {})", value != 0));
            });
        }
    }
    let sleep = b"bSleep";
    let begin = sleep.as_ptr() as u32;
    with_value(animal + 0x54, begin, || {
        with_value(animal + 0x58, begin + sleep.len() as u32, || {
            check_entity(&mut failures, "sleeping", animal_id, "assert(e:is_sleeping())");
        });
    });
    // A mate and a prey that are there, and ids that name something else.
    with_value(animal + animal_offsets::MATE_ID, animal_id, || {
        check_entity(&mut failures, "mate of", animal_id, "assert(e:mate() == e)");
    });
    with_value(animal + animal_offsets::MATE_ID, building_id, || {
        check_entity(&mut failures, "a building as mate of", animal_id, "assert(e:mate() == nil)");
    });
    with_value(animal + animal_offsets::PREY_ID, guest_id, || {
        check_entity(&mut failures, "prey of", animal_id, &format!("assert(e:prey() == zoo.entity({guest_id}))"));
    });
    // The goal's target, then the sub-goal's over it.
    with_value(keeper + 0x178, building_id, || {
        with_value(keeper + 0x17c, 0u32, || {
            check_entity(&mut failures, "target of", keeper_id, &format!("assert(e:target() == zoo.entity({building_id}))"));
        });
        with_value(keeper + 0x17c, animal_id, || {
            check_entity(&mut failures, "sub-goal target of", keeper_id, &format!("assert(e:target() == zoo.entity({animal_id}))"));
        });
    });
    with_value(keeper + 0x20c, 1u8, || check_entity(&mut failures, "moving", keeper_id, "assert(e:is_moving())"));
    with_value(keeper + 0x1f8, 77u32, || check_entity(&mut failures, "speed of", keeper_id, "assert(e:speed() == 77)"));

    let animal_type: u32 = get_from_memory(animal + 0x128);
    let species: u32 = get_from_memory(animal_type + 0x1ec);
    with_value(guest + guest_offsets::FAVOURITE_SPECIES, species, || {
        check_entity(&mut failures, "favourite of", guest_id, &format!("assert(e:favourite_species() == zoo.entity({animal_id}):type():type_name(), e:favourite_species())"));
    });
    // Seen twice, listed once.
    let seen = guest + guest_offsets::SAVED_IDS;
    let seen_end: u32 = get_from_memory(seen + 4);
    with_value(seen + 4, get_from_memory::<u32>(seen), || {
        for _ in 0..2 {
            crate::std_vectors::word_insert_n(seen, get_from_memory(seen + 4), &species as *const u32 as u32, 1);
        }
        check_entity(&mut failures, "species seen by", guest_id, &format!("local seen = e:seen_species() assert(#seen == 1 and seen[1] == zoo.entity({animal_id}):type():type_name())"));
        // The insert may have moved the storage, which the guest then keeps.
        save_to_memory(seen + 4, get_from_memory::<u32>(seen));
    });
    let seen_length = seen_end.saturating_sub(get_from_memory(seen));
    save_to_memory(seen + 4, get_from_memory::<u32>(seen) + seen_length.min(get_from_memory::<u32>(seen + 8) - get_from_memory::<u32>(seen)));
    let items = guest + guest_offsets::ITEMS;
    let slots: u32 = get_from_memory(items);
    let item = crate::ztitem::loaded_item_ids().first().copied().unwrap_or(0);
    if slots != 0 && item != 0 {
        let name = crate::ztitem::item_name(item).map(|name| String::from_utf8_lossy(&name).into_owned()).unwrap_or_default();
        with_value(slots, item, || {
            check_entity(&mut failures, "items of", guest_id, &format!("assert(table.find(e:items(), '{name}'), table.concat(e:items(), ' '))"));
        });
    } else {
        failures.push(format!("no item to give: slots {slots:#x}, item {item}"));
    }
    with_value(guest + guest_offsets::FLAG_0X339, 0u8, || {
        with_value(guest + 0x170, 1u32, || check_entity(&mut failures, "staying", guest_id, "assert(not e:is_leaving())"));
        with_value(guest + 0x170, 0x71u32, || check_entity(&mut failures, "on the leave goal", guest_id, "assert(e:is_leaving())"));
    });
    with_value(guest + guest_offsets::FLAG_0X339, 1u8, || check_entity(&mut failures, "decided to leave", guest_id, "assert(e:is_leaving())"));

    for (offset, method) in [
        (building_offsets::TOTAL_USERS, "total_user_count"),
        (building_offsets::THIS_MONTH_USERS, "user_count_this_month"),
        (building_offsets::LAST_MONTH_USERS, "user_count_last_month"),
        (building_offsets::UPGRADE_INDEX, "upgrade_level"),
    ] {
        with_value(building + offset, 31u32, || check_entity(&mut failures, method, building_id, &format!("assert(e:{method}() == 31)")));
    }
    for (offset, method) in [
        (building_offsets::PRICE, "price"),
        (building_offsets::TOTAL_INCOME, "total_income"),
        (building_offsets::THIS_MONTH_INCOME, "income_this_month"),
        (building_offsets::LAST_MONTH_INCOME, "income_last_month"),
        (building_offsets::TOTAL_UPKEEP, "total_upkeep"),
    ] {
        with_value(building + offset, 12.5f32, || check_entity(&mut failures, method, building_id, &format!("assert(e:{method}() == 12.5)")));
    }
    // 2003-01-01 as a `FILETIME`.
    let date: u64 = 126_858_528_000_000_000;
    with_value(building + building_offsets::CONSTRUCTION_DATE, date as u32, || {
        with_value(building + building_offsets::CONSTRUCTION_DATE + 4, (date >> 32) as u32, || {
            check_entity(&mut failures, "date of", building_id, "local built = e:built_on() assert(built.year == 2003 and built.month == 1 and built.day == 1)");
        });
    });
    let mut user = [guest_id, 0u32];
    let users = building + building_offsets::USERS;
    let begin = user.as_mut_ptr() as u32;
    with_value(users, begin, || {
        with_value(users + 4, begin + 8, || {
            check_entity(&mut failures, "users of", building_id, &format!("local users = e:users() assert(#users == 1 and users[1] == zoo.entity({guest_id}))"));
        });
    });

    let fence_type: u32 = get_from_memory(fence + 0x128);
    let life: i32 = get_from_memory(fence_type + 0x16c);
    if life > 0 {
        with_value(fence + BROKEN, 0u8, || {
            with_value(fence + CONDITION, life / 4, || {
                let expected = f64::from(life / 4) / f64::from(life);
                check_entity(&mut failures, "condition of", fence_id, &format!("assert(not e:is_broken() and e:condition() == {expected})"));
            });
        });
    } else {
        failures.push("the fence's type has no life".to_string());
    }
    with_value(fence + BROKEN, 1u8, || check_entity(&mut failures, "a broken fence", fence_id, "assert(e:is_broken() and e:condition() == 0)"));

    // Every method raises on a stale handle.
    match types_of_class("guest").into_iter().find_map(|entity_type| spawn(entity_type, path).ok()) {
        Some(gone) => {
            let id: u32 = get_from_memory(gone + 0x124);
            check_entity(&mut failures, "taking a handle to", id, "stale = e");
            remove(gone);
            check_entity(
                &mut failures,
                "the stale handle",
                id,
                "for _, method in { 'goal', 'target', 'speed', 'is_moving', 'is_in_show', 'happiness', 'hunger', 'health', 'thirst', 'bathroom', 'energy',
                    'gender', 'is_young', 'is_sick', 'is_sleeping', 'is_escaped', 'is_boxed', 'is_egg', 'is_dying', 'mate', 'prey', 'sell_price',
                    'favourite_species', 'seen_species', 'items', 'is_leaving', 'monthly_wage', 'price', 'users', 'total_user_count',
                    'user_count_this_month', 'user_count_last_month', 'total_income', 'income_this_month', 'income_last_month',
                    'total_upkeep', 'built_on', 'upgrade_level', 'is_broken', 'condition' } do
                    raises(method, 'no longer exists')
                end",
            );
        }
        None => failures.push("no guest to remove".to_string()),
    }

    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    save_to_memory(game_mgr + 4, was_running);
    events::clear();
    reset_console();

    finish_test(test_name, failures, failure_log)
}

/// A client on its own thread talks to a server inside the game, while this (the game) thread runs what arrives.
pub(crate) fn run_scripting_console_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_CONSOLE_LIVE";
    let timeout = Duration::from_secs(10);
    let mut failures = Vec::new();

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(err) => return finish_test(test_name, vec![format!("cannot bind a port: {err}")], failure_log),
    };
    let address = listener.local_addr().expect("a bound listener has an address");
    let requests = command_console::request_sender();
    thread::spawn(move || command_console::server::serve(listener, requests));

    let long = "0123456789".repeat(500);
    let cases = [
        ("return ping()".to_string(), true, "pong".to_string()),
        ("error('over the wire', 0)".to_string(), false, "over the wire".to_string()),
        (format!("return '{long}'"), true, long),
    ];
    let sent = cases.clone();
    let client = thread::spawn(move || -> std::io::Result<Vec<Response>> {
        let mut stream = TcpStream::connect(address)?;
        stream.set_read_timeout(Some(timeout))?;
        sent.iter()
            .map(|(code, ..)| {
                write_request(&mut stream, code)?;
                read_response(&mut stream)
            })
            .collect()
    });

    let started = Instant::now();
    while !client.is_finished() && started.elapsed() < 2 * timeout {
        command_console::call_next_command();
        thread::sleep(Duration::from_millis(1));
    }

    match client.is_finished().then(|| client.join()) {
        Some(Ok(Ok(responses))) => {
            for ((code, ok, text), response) in cases.iter().zip(responses) {
                let matches = if *ok { response.text == *text } else { response.text.contains(text) };
                if response.ok != *ok || !matches {
                    failures.push(format!("{code:?} gave {response:?}, expected ok={ok} with {text:?}"));
                }
            }
        }
        Some(Ok(Err(err))) => failures.push(format!("the client failed: {err}")),
        Some(Err(_)) => failures.push("the client panicked".to_string()),
        None => failures.push("the client did not finish".to_string()),
    }

    finish_test(test_name, failures, failure_log)
}

/// The console's `updateSim` hook, installed here as `lib.rs` installs it, runs what is queued.
pub(crate) fn run_scripting_console_hook_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_CONSOLE_HOOK_LIVE";
    let mut failures = Vec::new();

    // Otherwise the hook's first run listens on the configured port, which another program may hold.
    command_console::start_server(|| "127.0.0.1:0".to_string());
    command_console::zoo_console::init();
    let status = command_console::zoo_console::status();
    // Without the hook the call below reaches the battery's own `updateSim` detour, which would re-enter the battery.
    if status.is_empty() || !status.iter().all(|&(_, enabled)| enabled) {
        return finish_test(test_name, vec![format!("the hook is not installed: {status:?}")], failure_log);
    }

    // `updateSim` returns at once for an app that holds the simulation, so only the queue is run.
    let mut app = vec![0u32; 0x500 / 4];
    app[0x440 / 4] = 1;
    let reply = command_console::submit("return ping()".to_string());
    unsafe { UPDATE_SIM.hooked()(app.as_ptr(), 0) };

    let switched = set_enabled_count(false, |module, _| module.ends_with("command_console::zoo_console"));
    if switched != status.len() {
        failures.push(format!("switched off {switched} of the hook's {} detours", status.len()));
    }
    match reply.try_recv() {
        Ok(Response { ok: true, text }) if text == "pong" => {}
        got => failures.push(format!("the queued request gave {got:?}")),
    }

    finish_test(test_name, failures, failure_log)
}

/// How often the game had loaded its types by its first tick, before any test loaded them itself.
static STARTUP_TYPE_LOADS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn note_startup() {
    STARTUP_TYPE_LOADS.store(GAME_TYPE_LOADS.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Queued before boot, so that it runs with the installed mods' scripts, from `loadTypes`. It leaves the types as they
/// were.
pub(crate) fn queue_startup_mod() {
    const MAIN: &str = "local zoo = require('@openzt')
        assert(#zoo.types('animal') > 0 and #zoo.types('building') > 0, 'no types')
        local animal = zoo.types('animal')[1]
        assert(zoo.find_type('animal', animal:type_name(), animal:subtype_name()) == animal)
        animal:set('attractiveness', animal:get('attractiveness'))
        local item = zoo.types('item')[1]
        assert(item, 'no items')
        item:set('hunger_delta', item:get('hunger_delta'))";
    mod_scripts::queue("live.startup", [("scripts/main.luau", MAIN.as_bytes())]);
}

/// Mods' scripts run once, when the game has loaded its types, which it does only at startup. What is written to a type
/// later is gone once the world is replaced, whether or not the game reads it again: it does not re-read the items.
pub(crate) fn run_scripting_startup_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_STARTUP_LIVE";
    let mut failures = Vec::new();

    let loads = STARTUP_TYPE_LOADS.load(Ordering::Relaxed);
    if loads != 1 {
        failures.push(format!("the game loaded its types {loads} times while starting"));
    }
    let status = mod_scripts::status("live.startup");
    if status != Some(Ok(())) {
        failures.push(format!("the startup mod's status is {status:?}"));
    }

    reset_console();
    let check = |failures: &mut Vec<String>, what: &str, code: &str| {
        let code = format!("local zoo = require('@openzt') local animal, item = zoo.types('animal')[1], zoo.types('item')[1]\n{code}");
        if let Err(e) = execute_within(&code, Duration::from_secs(60)) {
            failures.push(format!("{what}: {e}"));
        }
    };
    check(
        &mut failures,
        "setting",
        "attractiveness, delta = animal:get('attractiveness'), item:get('hunger_delta')
        animal:set('attractiveness', attractiveness + 1000)
        item:set('hunger_delta', delta + 1000)",
    );
    // With no scenario running, as at the main menu, a load sets the game up as a new game does.
    let scenario_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + 0x0023_8ff8);
    unsafe { ABORT_SCENARIO.hooked()(scenario_mgr as *const u32) };
    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    check(
        &mut failures,
        "after a first load",
        "assert(animal:get('attractiveness') == attractiveness, `the animal type kept {animal:get('attractiveness')}`)
        assert(item:get('hunger_delta') == delta, `the item has {item:get('hunger_delta')}`)",
    );
    events::clear();
    reset_console();

    finish_test(test_name, failures, failure_log)
}

/// Mods' scripts in their own states, run on the game thread.
pub(crate) fn run_scripting_mod_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_MOD_LIVE";
    let mut failures = Vec::new();

    let cases: [(&str, &str, Option<&str>); 6] = [
        ("live.good", "shared = 1 assert(require('@openzt').version == 1) assert(require('./helper') == 'help') print(shared)", None),
        ("live.failing", "error('broken')", Some("broken")),
        ("live.looping", "while true do pcall(function() while true do end end) end", Some("time budget")),
        ("live.hoarding", "kept = {} while true do kept[#kept + 1] = string.rep('x', 65536) .. #kept end", Some("memory")),
        ("live.escaping", "require('../../secret')", Some("error requiring module")),
        ("live.after", "assert(shared == nil and io == nil and os == nil and loadstring == nil and getfenv == nil)", None),
    ];
    for (mod_id, main, _) in cases {
        // The memory limit must be what stops a script which fills it, so only the looping one gets a short budget.
        mod_scripts::queue(mod_id, [("scripts/main.luau", main.as_bytes()), ("scripts/helper.luau", "return 'help'".as_bytes())]);
        let budget = if mod_id == "live.looping" { Duration::from_millis(100) } else { Duration::from_secs(60) };
        mod_scripts::run_queued_within(budget);
    }
    for (mod_id, _, disabled_for) in cases {
        match (mod_scripts::status(mod_id), disabled_for) {
            (Some(Ok(())), None) => {}
            (Some(Err(e)), Some(reason)) if e.contains(reason) => {}
            (status, _) => failures.push(format!("{mod_id}: expected {disabled_for:?}, got {status:?}")),
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_scripting_luau_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_LUAU_LIVE";
    let mut failures = Vec::new();

    let version = execute_lua("return _VERSION");
    if !version.as_ref().is_ok_and(|version| version.starts_with("Luau")) {
        failures.push(format!("_VERSION is {version:?}"));
    }

    // STRING_ID is in the game's own language DLLs.
    const STRING_ID: u32 = 9211;
    let game_string = load_string_by_id(STRING_ID);
    match &game_string {
        Some(expected) => {
            // Parenthesised to take the string alone.
            let got = execute_lua(&format!("return (get_string({STRING_ID}))"));
            if got.as_ref() != Ok(expected) {
                failures.push(format!("get_string({STRING_ID}) gave {got:?}, expected {expected:?}"));
            }
        }
        None => failures.push(format!("the game has no string {STRING_ID}")),
    }

    let globals = execute_lua("return _G");
    if !globals.as_ref().is_ok_and(|g| g.contains("_G = <cycle>") && g.contains("ping = <function>") && !g.contains("truncated")) {
        failures.push(format!("_G gave {globals:?}"));
    }

    let cases = [
        ("return ping()", "pong"),
        ("print('printed', ping()) return 1, nil", "printed\tpong\n1\tnil"),
        // 10^8 visits to format, were the formatter's work not limited.
        (
            "local t = {} for level = 1, 8 do local u = {} for i = 1, 10 do u[{}] = t end t = u end return t, 1",
            "<too much to format>\t1",
        ),
        ("local x = 1", ""),
        // The game runs the x87 unit at 24-bit precision; the VM's doubles must not be rounded to it.
        ("local a, b = tonumber('16777216'), tonumber('1') return a + b", "16777217"),
        ("local a, b = tonumber('0.1'), tonumber('0.2') return a + b", "0.30000000000000004"),
        ("local ok, err = pcall(error, 'boom', 0) return `{ok} {err}`", "false boom"),
        ("return (pcall(get_string))", "false"),
        // A failed lookup raises, and the command's message reaches the script.
        ("local ok, err = pcall(get_string, 4294967295) return ok, string.find(tostring(err), 'not found', 1, true) ~= nil", "false\ttrue"),
        ("local kept = {} for i = 1, 50000 do kept[i] = { tostring(i) } end kept = nil collectgarbage() return 'collected'", "collected"),
    ];
    for (code, expected) in cases {
        let got = execute_lua(code);
        if got.as_deref() != Ok(expected) {
            failures.push(format!("{code:?} gave {got:?}, expected {expected:?}"));
        }
    }

    for (code, expected) in [("error('uncaught')", "uncaught"), ("get_string()", "bad argument"), ("return (", "syntax error"), ("get_extension('no.such')", "No extension 'no.such'")] {
        let got = execute_lua(code);
        if !got.as_ref().is_err_and(|err| err.contains(expected)) {
            failures.push(format!("{code:?} gave {got:?}, expected an error containing {expected:?}"));
        }
    }

    let after = execute_lua("return ping()");
    if after.as_deref() != Ok("pong") {
        failures.push(format!("the state is unusable after errors: {after:?}"));
    }

    // The interrupt and the memory limit, with the errors they raise unwinding through Luau on the game thread.
    let (short, long) = (Duration::from_millis(100), Duration::from_secs(60));
    for (code, budget, expected) in [
        ("while true do end", short, "time budget"),
        ("while true do pcall(function() while true do end end) end", short, "time budget"),
        ("local t = {} while true do t[#t + 1] = string.rep('x', 65536) .. #t end", long, "memory"),
        ("kept = {} while true do kept[#kept + 1] = { #kept } end", long, "state was reset"),
    ] {
        let got = execute_within(code, budget);
        if !got.as_ref().is_err_and(|err| err.contains(expected)) {
            failures.push(format!("{code:?} gave {got:?}, expected an error containing {expected:?}"));
        }
        let after = execute_lua("return ping(), kept");
        if after.as_deref() != Ok("pong\tnil") {
            failures.push(format!("the state is unusable after {code:?}: {after:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
