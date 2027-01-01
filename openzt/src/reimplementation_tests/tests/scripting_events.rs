//! The gameplay events of the scripting API against the loaded test zoo: each source driven once, and the events that
//! reach handlers counted.

use std::time::Duration;

use openzt_detour::generated::{
    bfscenariomgr::ADD_GOAL,
    standalone::{CHANGE_ANIMAL_NAME, OPERATOR_NEW},
    ztanimal::{DO_BABY_TO_ADULT_CHECK, DO_ESCAPED_CHECK, DO_HEALTH_CHECK, F_CHECK_REPRODUCTION, UPDATE_STATUS_VARIABLES},
    ztbuilding::REMOVE_USER,
    ztgoalleave,
    zthabitat::{self, ACCEPT_DONATION},
    zthabitatmgr::{GET_ZOO_ENTRANCE_TILE, REMOVE_HABITAT_0},
    ztmapview::{REMOVE_SELECTED_ENTITY as DELETE_KEY, SET_SELECTED_ENTITY_0},
    ztui_general::REMOVE_SELECTED_ENTITY as SELL_BUTTON,
    ztshow::{CLEAR_SHOW_SCRIPT_STATES, RUN, START, STOP_1},
    ztscenariomgr::ADD_CASH as SCENARIO_ADD_CASH,
    ztui_gameopts::START_NEW_GAME,
    zoostatus::{F_CREATE_GUEST, INCREASE_ENDOWMENT, SPEND_CONSTRUCTION, SPEND_RESEARCH},
};

use super::scripting_actions::{earned_awards, unfinished_program};
use super::scripting_changes::{check, prepare_subjects, set_running, tick_accumulators};
use super::zthabitatmgr::HabitatGridSnapshot;
use super::ztshow::find_real_show_tank_habitat;
use crate::bfentity::geometry::get_tile;
use crate::encoding_utils::decode_game_text;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo;
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::scenario_dialog_recorder;
use crate::scripting::{build_paying, definitions, events, execute_within, force_onto, reset_console, sources};
use crate::util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::zoostatus::ZooStatus;
use crate::ztanimal::ZTAnimal;
use crate::zthabitat::tank_exhibit::ZTTankExhibit;
use crate::zthabitatmgr::ZTHabitat;
use crate::ztgame::mgr::ztgamemgr::command_add_cash;

const ENTITY_NAME: u32 = 0x108;
const ENTITY_TYPE: u32 = 0x128;
const ZOO_STATUS: u32 = 0x10;
const MAX_GUESTS: u32 = 0x68;
const AWARD_MGR_RVA: u32 = 0x0023_90e8;
/// An animal type's birth chance in percent.
const TYPE_BIRTH_PERCENT: u32 = 0x278;
/// An animal type's flag for laying eggs.
const TYPE_LAYS_EGGS: u32 = 0x404;
const SCENARIO_GOALS: u32 = 0x34;
/// The map view's flag to ask before selling or firing.
const MAPVIEW_CONFIRMS: u32 = 0x456;

const SETUP: &str = "names = {
    'month_started', 'day_started', 'entity_added', 'entity_removed', 'player_built', 'animal_bought', 'animal_born',
    'egg_laid', 'egg_hatched', 'animal_grew_up', 'animal_died', 'animal_escaped', 'guest_arrived', 'guest_left', 'donation_made',
    'purchase_made', 'exhibit_created', 'exhibit_removed', 'fence_broke', 'show_started', 'show_ended',
    'research_completed', 'award_granted', 'goal_changed', 'money_changed', 'renamed', 'zoo_loaded',
    'player_sold', 'player_removed', 'animal_fell_sick', 'animal_recaptured',
}
seen = {}
-- What a payload had that the definition file does not give it, or lacked that it does.
misshapen = {}
for _, name in names do
    seen[name] = {}
    zoo.on(name, function(e)
        table.insert(seen[name], e)
        for key in e do
            if declared[name][key] == nil then table.insert(misshapen, `{name}.{key} is not defined`) end
        end
        for key, optional in declared[name] do
            if not optional and e[key] == nil then table.insert(misshapen, `{name} has no {key}`) end
        end
    end)
end
function clear_seen()
    for _, name in names do table.clear(seen[name]) end
end
function one(name)
    assert(#seen[name] == 1, `{#seen[name]} {name} events`)
    return seen[name][1]
end
function none(...)
    for _, name in { ... } do assert(#seen[name] == 0, `{#seen[name]} {name} events`) end
end
function money(reason)
    for _, e in seen.money_changed do
        if e.reason == reason then return e.amount end
    end
    error(`no money_changed for {reason}`)
end
function around(t, reach)
    local tiles = {}
    for r = 0, reach do
        for dx = -r, r do
            for dy = -r, r do
                if math.max(math.abs(dx), math.abs(dy)) == r then table.insert(tiles, { x = t.x + dx, y = t.y + dy }) end
            end
        end
    end
    return tiles
end
function spawn_in(type, tiles)
    for _, tile in tiles do
        local e = zoo.spawn(type, tile)
        if e then return e end
    end
    error(`no tile takes {type}`)
end";

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn zoo_status() -> u32 {
    globals().ztgamemgr_ptr() as u32 + ZOO_STATUS
}

/// The Lua table of the fields the definition file gives each event, each with whether it may be nil.
fn declared_payloads() -> String {
    let events = events::NAMES.map(|name| {
        let fields: String = definitions::payload_of(name).into_iter().map(|(field, optional)| format!("{field} = {optional}, ")).collect();
        format!("{name} = {{ {fields}}},")
    });
    format!("declared = {{ {} }}", events.concat())
}

/// What `code` returns, or a failure.
fn value(failures: &mut Vec<String>, what: &str, code: &str) -> String {
    execute_within(&format!("zoo = require('@openzt') {code}"), Duration::from_secs(60)).unwrap_or_else(|e| {
        failures.push(format!("{what}: {e}"));
        String::new()
    })
}

/// The address of the entity the console calls `name`.
fn address(failures: &mut Vec<String>, name: &str) -> u32 {
    let id: i32 = value(failures, name, &format!("return {name}:id()")).parse().unwrap_or(0);
    globals().ztworldmgr().get_entity(id, false) as u32
}

/// The tiles of the Lua list `expression`.
fn tiles(failures: &mut Vec<String>, expression: &str) -> Vec<[i32; 2]> {
    let code = format!("local out = {{}} for _, t in {expression} do table.insert(out, `{{t.x}},{{t.y}}`) end return table.concat(out, ';')");
    value(failures, expression, &code)
        .split(';')
        .filter_map(|tile| tile.split_once(','))
        .filter_map(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?]))
        .collect()
}

/// Runs `action`, delivers what it raised, and has the console assert `code` about it.
fn expect(failures: &mut Vec<String>, what: &str, action: impl FnOnce(&mut Vec<String>), code: &str) {
    check(failures, what, "clear_seen()");
    events::clear();
    action(failures);
    events::deliver_all();
    check(failures, what, code);
}

fn check_money(failures: &mut Vec<String>) {
    let mut copy = vec![0u32; std::mem::size_of::<ZooStatus>() / 4];
    expect(
        failures,
        "money",
        |_| unsafe {
            SPEND_RESEARCH.hooked()(zoo_status() as *const u32, 12.0);
            INCREASE_ENDOWMENT.hooked()(zoo_status() as *const u32, 5.0);
            // Records on a copy are not the zoo's.
            SPEND_RESEARCH.hooked()(copy.as_mut_ptr(), 3.0);
        },
        "assert(#seen.money_changed == 2, `{#seen.money_changed} events`)
        assert(money('research') == -12 and money('endowment') == 5)",
    );
    expect(
        failures,
        "cash set by a script",
        |failures| check(failures, "adding", "zoo.cash.add(5) zoo.cash.set_balance(zoo.cash.balance() - 2) zoo.cash.add(0)"),
        "assert(#seen.money_changed == 2, `{#seen.money_changed} events`)
        local added, set = table.unpack(seen.money_changed)
        assert(added.amount == 5 and added.reason == 'script' and added.mod == 'console', `{added.amount} {added.reason} {added.mod}`)
        assert(set.amount == -2 and set.reason == 'script' and set.mod == 'console', `{set.amount} {set.reason}`)",
    );
    expect(
        failures,
        "cash added by a scenario",
        |_| unsafe { SCENARIO_ADD_CASH.hooked()(7.0) },
        "local e = one('money_changed') assert(e.amount == 7 and e.reason == 'scenario' and e.mod == nil, `{e.amount} {e.reason}`)",
    );
    expect(
        failures,
        "cash added by the console's command",
        |failures| {
            if let Err(e) = command_add_cash(3.0) {
                failures.push(format!("add_cash: {e}"));
            }
        },
        "local e = one('money_changed') assert(e.amount == 3 and e.reason == 'script' and e.mod == 'console', `{e.amount} {e.reason}`)",
    );
    expect(
        failures,
        "a new day",
        |_| globals().ztgamemgr().update_sim(12_000),
        "local date, now = one('day_started').date, zoo.date()
        assert(date.year == now.year and date.month == now.month and date.day == now.day)",
    );
}

/// Buying a building and an animal, undoing the second, and charging what builds nothing.
fn check_building(failures: &mut Vec<String>) {
    check(
        failures,
        "a building to copy",
        "for _, e in zoo.buildings() do
            if e:type():get('deletable') then model = e break end
        end
        assert(model, 'the zoo has no building which can be deleted')",
    );
    let building = address(failures, "model");
    let animal = address(failures, "animal");
    if building == 0 || animal == 0 {
        return;
    }
    let near_building = tiles(failures, "around(model:tile(), 15)");
    let in_home = tiles(failures, "home:tiles()");
    let pay = |failures: &mut Vec<String>, subject: u32, class: &str, places: &[[i32; 2]], cost: f32| {
        let entity_type = get_from_memory(subject + ENTITY_TYPE);
        let placed = places.iter().find_map(|&tile| build_paying(entity_type, class, tile, cost).ok().flatten());
        if placed.is_none() {
            failures.push(format!("no tile takes a paid {class}"));
        }
        let id = placed.map_or(0, |entity| get_from_memory::<u32>(entity + 0x124));
        check(failures, "the placed entity", &format!("placed = zoo.entity({id})"));
    };
    expect(
        failures,
        "building",
        |failures| pay(failures, building, "building", &near_building, 50.0),
        "local e = one('player_built')
        assert(e.cost == 50 and e.entity == placed, `{e.entity} for {e.cost}`)
        none('animal_bought')
        assert(money('construction') == -50)",
    );
    expect(
        failures,
        "buying an animal",
        |failures| pay(failures, animal, "animal", &in_home, 200.0),
        "local e = one('animal_bought')
        assert(e.cost == 200 and e.animal == placed, `{e.animal} for {e.cost}`)
        none('player_built')
        assert(money('animals') == -200)",
    );
    expect(
        failures,
        "undoing",
        |_| crate::ztmapview::undo_last_action::undo_last_action(crate::bfuimgr::map_view()),
        "assert(not placed:exists(), 'the animal was not removed')
        none('player_built', 'animal_bought', 'player_sold', 'player_removed')
        assert(#seen.entity_removed >= 1)",
    );
    expect(
        failures,
        "construction of no entity",
        |_| unsafe { SPEND_CONSTRUCTION.hooked()(zoo_status() as *const u32, 30.0) },
        "local e = one('player_built')
        assert(e.cost == 30 and e.entity == nil)",
    );
}

fn check_donations(failures: &mut Vec<String>) {
    let animal = address(failures, "animal");
    if animal == 0 {
        return;
    }
    // SAFETY: the animal is a live entity.
    let tile = unsafe { get_tile(animal) };
    let [x, y]: [i32; 2] = get_from_memory(tile + 0x34);
    let habitat = globals().zthabitatmgr().get_habitat_ptr(x, y);
    expect(
        failures,
        "a donation to an exhibit",
        |_| unsafe { ACCEPT_DONATION.hooked()(habitat as *const u32, 7.0) },
        "local e = one('donation_made')
        assert(e.amount == 7 and e.exhibit == home, `{e.amount} to {e.exhibit}`)
        assert(money('donations') == 7)",
    );
    expect(
        failures,
        "a donation to the zoo",
        |failures| check(failures, "donating", "zoo.cash.donate(3)"),
        "local e = one('donation_made')
        assert(e.amount == 3 and e.exhibit == nil)",
    );
}

/// Births, hatching, growing up, escaping and dying.
fn check_animals(failures: &mut Vec<String>) {
    check(
        failures,
        "young animals",
        "local young = zoo.find_type('animal', animal:type():type_name(), 'y')
        assert(young, 'the species has no young')
        young_one, young_two, young_three = spawn_in(young, home:tiles()), spawn_in(young, home:tiles()), spawn_in(young, home:tiles())",
    );
    let [parent, first, second, third] = ["animal", "young_one", "young_two", "young_three"].map(|name| address(failures, name));
    if [parent, first, second, third].contains(&0) {
        return;
    }
    let parent_type: u32 = get_from_memory(parent + ENTITY_TYPE);
    let chance: i32 = get_from_memory(parent_type + TYPE_BIRTH_PERCENT);
    save_to_memory(parent_type + TYPE_BIRTH_PERCENT, 100i32);
    expect(
        failures,
        "a birth",
        |failures| {
            if !unsafe { F_CHECK_REPRODUCTION.hooked()(parent as *const i32) } {
                failures.push("the animal could not reproduce".to_string());
            }
        },
        "local born = seen.animal_born
        assert(#born >= 1 and #born == #seen.entity_added, `{#born} births of {#seen.entity_added} entities`)
        for _, e in born do assert(e.animal:exists() and e.parent ~= nil and e.parent ~= e.animal) end
        none('egg_laid')
        baby = born[1].animal",
    );
    let baby = address(failures, "baby");
    if baby != 0 {
        let baby_type: u32 = get_from_memory(baby + ENTITY_TYPE);
        let lays: u8 = get_from_memory(baby_type + TYPE_LAYS_EGGS);
        save_to_memory(baby_type + TYPE_LAYS_EGGS, 1u8);
        expect(
            failures,
            "an egg being laid",
            |failures| {
                if !unsafe { F_CHECK_REPRODUCTION.hooked()(parent as *const i32) } {
                    failures.push("the animal could not lay an egg".to_string());
                }
            },
            "local laid = seen.egg_laid
            assert(#laid >= 1 and #laid == #seen.entity_added, `{#laid} eggs of {#seen.entity_added} entities`)
            for _, e in laid do assert(e.animal:is_egg() and e.parent ~= nil) end
            none('animal_born')",
        );
        save_to_memory(baby_type + TYPE_LAYS_EGGS, lays);
    }
    save_to_memory(parent_type + TYPE_BIRTH_PERCENT, chance);
    expect(
        failures,
        "growing up",
        |_| {
            save_to_memory(first + crate::ztanimal::animal_offsets::BABY_TO_ADULT_COUNTDOWN, 0u32);
            unsafe {
                DO_BABY_TO_ADULT_CHECK.hooked()(first as *const u32);
                DO_BABY_TO_ADULT_CHECK.hooked()(first as *const u32);
            }
        },
        "assert(one('animal_grew_up').animal == young_one)",
    );
    ZTAnimal(second).set_egg(true);
    expect(
        failures,
        "hatching",
        |_| {
            ZTAnimal(second).finish_hatch();
            ZTAnimal(second).finish_hatch();
        },
        "assert(one('egg_hatched').animal == young_two)",
    );
    expect(
        failures,
        "dying",
        |failures| {
            check(failures, "killing", "young_two:kill() young_two:kill()");
            ZTAnimal(second).set_dying(true);
        },
        "assert(one('animal_died').animal == young_two)",
    );
    expect(
        failures,
        "being eaten",
        |_| {
            ZTAnimal(parent).consume(third);
            ZTAnimal(parent).consume(third);
        },
        "assert(one('animal_died').animal == young_three)",
    );
    // SAFETY: the animal is a live entity.
    let [x, y]: [i32; 2] = get_from_memory(unsafe { get_tile(parent) } + 0x34);
    ZTAnimal(parent).set_home_habitat(globals().zthabitatmgr().get_habitat_ptr(x, y));
    expect(
        failures,
        "escaping",
        |_| {
            ZTAnimal(parent).set_escaped(1);
            ZTAnimal(parent).set_escaped(1);
        },
        "local e = one('animal_escaped')
        assert(e.animal == animal and e.exhibit == home, `{e.animal} from {e.exhibit}`)",
    );
    // It stands in its exhibit, so the next escape check takes it back.
    expect(
        failures,
        "found inside an exhibit",
        |_| {
            for _ in 0..2 {
                save_to_memory(parent + crate::ztanimal::animal_offsets::ESCAPED_COUNTDOWN, 0u32);
                unsafe { DO_ESCAPED_CHECK.hooked()(parent as *const u32) };
            }
        },
        "assert(one('animal_recaptured').animal == animal)",
    );
    ZTAnimal(first).set_escaped(1);
    expect(
        failures,
        "boxing an escaped animal",
        |_| {
            ZTAnimal(first).box_animal();
            ZTAnimal(first).box_animal();
        },
        "assert(one('animal_recaptured').animal == young_one)",
    );
}

/// An animal made sick by a script, by its needs and by its health check.
fn check_sickness(failures: &mut Vec<String>) {
    check(failures, "a patient", "patient = spawn_in(animal:type(), home:tiles())");
    let patient = address(failures, "patient");
    if patient == 0 {
        return;
    }
    let cure = || ZTAnimal(patient).set_sick(false);
    let fell_sick = "assert(one('animal_fell_sick').animal == patient and patient:is_sick())";
    cure();
    expect(failures, "sick by script", |failures| check(failures, "set_sick", "patient:set_sick(true) patient:set_sick(true)"), fell_sick);
    cure();
    expect(
        failures,
        "sick by its needs",
        |_| {
            save_to_memory(patient + crate::ztanimal::animal_offsets::HEALTH_PENDING, -100_000i32);
            unsafe {
                UPDATE_STATUS_VARIABLES.hooked()(patient as *const u32);
                UPDATE_STATUS_VARIABLES.hooked()(patient as *const u32);
            }
        },
        fell_sick,
    );
    cure();
    expect(
        failures,
        "sick by its health check",
        |_| {
            save_to_memory(patient + crate::ztanimal::animal_offsets::HEALTH, 0i32);
            for _ in 0..2 {
                save_to_memory(patient + crate::ztanimal::animal_offsets::HEALTH_COUNTDOWN, 0u32);
                unsafe { DO_HEALTH_CHECK.hooked()(patient as *const u32) };
            }
        },
        fell_sick,
    );
}

/// The player's removals, each as its button or key makes it, and those which are not the player's.
fn check_removals(failures: &mut Vec<String>) {
    let view = crate::bfuimgr::map_view();
    let asks: u8 = get_from_memory(view + MAPVIEW_CONFIRMS);
    save_to_memory(view + MAPVIEW_CONFIRMS, 0u8);
    check(
        failures,
        "things to remove",
        "shop_model = nil
        for _, e in zoo.buildings() do
            if e:type():get('deletable') then shop_model = e:type() break end
        end
        shed = spawn_in(shop_model, around(building:tile(), 20))
        guard = spawn_in(keeper:type(), around(building:tile(), 20))
        kept = spawn_in(keeper:type(), around(building:tile(), 20))
        beast = spawn_in(animal:type(), home:tiles())
        scripted = spawn_in(shop_model, around(building:tile(), 20))
        shed_id, guard_id, beast_id = shed:id(), guard:id(), beast:id()
        shed_kind = shed:type():type_name()",
    );
    let [shed, guard, kept, beast] = ["shed", "guard", "kept", "beast"].map(|name| address(failures, name));
    if [shed, guard, kept, beast].contains(&0) {
        save_to_memory(view + MAPVIEW_CONFIRMS, asks);
        return;
    }
    let select = |entity: u32| unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, entity as *const u32, true) };
    let press_delete = |entity: u32| {
        select(entity);
        unsafe { DELETE_KEY.hooked()(view as *const u32, 0) };
    };
    expect(
        failures,
        "selling a building",
        |_| press_delete(shed),
        "local e = one('player_sold')
        assert(e.id == shed_id and e.type:type_name() == shed_kind and e.refund > 0, `{e.id} for {e.refund}`)
        assert(math.abs(money('construction_refunds') - e.refund) < 0.01)
        none('player_removed')
        assert(not shed:exists())",
    );
    expect(
        failures,
        "firing a keeper",
        |_| press_delete(guard),
        "assert(one('player_removed').id == guard_id)
        none('player_sold')
        assert(not guard:exists())",
    );
    expect(
        failures,
        "selling an animal with the panel's button",
        |_| {
            select(beast);
            unsafe { SELL_BUTTON.hooked()() };
        },
        "local e = one('player_sold')
        assert(e.id == beast_id and e.refund > 0, `{e.id} for {e.refund}`)
        assert(math.abs(money('animal_refunds') - e.refund) < 0.01)
        none('player_removed')",
    );
    save_to_memory(view + MAPVIEW_CONFIRMS, 1u8);
    expect(
        failures,
        "declining to fire",
        |failures| {
            scenario_dialog_recorder::begin_capture();
            press_delete(kept);
            let dialogs = scenario_dialog_recorder::end_capture();
            if dialogs.len() != 1 {
                failures.push(format!("firing asked {dialogs:?}"));
            }
        },
        "none('player_sold', 'player_removed', 'entity_removed')
        assert(kept:exists())",
    );
    save_to_memory(view + MAPVIEW_CONFIRMS, 0u8);
    expect(
        failures,
        "removal by a script",
        |failures| check(failures, "remove and fire", "scripted:remove() kept:fire()"),
        "assert(#seen.entity_removed == 2)
        none('player_sold', 'player_removed')",
    );
    check_tank_sell_off(failures);
    save_to_memory(view + MAPVIEW_CONFIRMS, asks);
}

/// A tank sells off what may not stand in it.
fn check_tank_sell_off(failures: &mut Vec<String>) {
    check(failures, "something to strand", "stranded = spawn_in(shop_model, around(building:tile(), 20)) stranded_id = stranded:id()");
    let stranded = address(failures, "stranded");
    let tank_tiles = tiles(failures, "pool:tiles()");
    let Some(&[x, y]) = tank_tiles.first() else { return };
    let tank = globals().zthabitatmgr().get_habitat_ptr(x, y);
    if stranded == 0 || tank == 0 {
        failures.push("there is no tank to sell off from".to_string());
        return;
    }
    if !tank_tiles.iter().any(|&tile| matches!(force_onto(stranded, tile), Ok(true))) {
        failures.push("no tank tile would hold the building".to_string());
        return;
    }
    expect(
        failures,
        "a tank selling off",
        // SAFETY: the address is a live tank exhibit's.
        |_| {
            unsafe { ref_from_memory::<ZTTankExhibit>(tank) }.remove_illegal_entities(1, false);
        },
        "assert(not stranded:exists(), 'the building was not sold off')
        local found
        for _, e in seen.player_sold do
            if e.id == stranded_id then found = e end
        end
        assert(found and found.refund > 0)
        assert(#seen.player_sold + #seen.player_removed == #seen.entity_removed)",
    );
}

/// Guests arriving, buying and leaving.
fn check_guests(failures: &mut Vec<String>) {
    let max_guests: i32 = get_from_memory(zoo_status() + MAX_GUESTS);
    save_to_memory(zoo_status() + MAX_GUESTS, 100_000i32);
    expect(
        failures,
        "a guest arriving",
        |_| unsafe { F_CREATE_GUEST.hooked()(zoo_status() as *const u32) },
        "assert(one('guest_arrived').guest:exists())",
    );
    save_to_memory(zoo_status() + MAX_GUESTS, max_guests);

    check(
        failures,
        "a shop",
        "local shop_type
        for _, t in zoo.types('building') do
            if t:get('commerce') and not t:get('user_uses_exit') and not t:get('return_building') and t:get('default_cost') > 0 then
                local ok, e = pcall(spawn_in, t, around(building:tile(), 20))
                if ok then shop = e break end
            end
        end
        assert(shop, 'no shop could be placed')",
    );
    let [shop, guest, leaver] = ["shop", "guest", "leaver"].map(|name| address(failures, name));
    if [shop, guest, leaver].contains(&0) {
        return;
    }
    expect(
        failures,
        "a purchase",
        |_| {
            unsafe { REMOVE_USER.hooked()(shop as *const u32, guest as *const i32, 0) };
        },
        "local e = one('purchase_made')
        assert(e.guest == guest and e.building == shop and e.amount > 0, `{e.guest} paid {e.amount} at {e.building}`)
        assert(math.abs(money('concessions') - e.amount) < 0.01)",
    );
    check(failures, "the leaver", "leaver_id = leaver:id()");
    expect(
        failures,
        "a guest leaving",
        |_| unsafe {
            let goal = OPERATOR_NEW.hooked()(0x20) as *const u32;
            ztgoalleave::CONSTRUCTOR.hooked()(goal, leaver as *const u32, 113);
            ztgoalleave::COMPLETE.hooked()(goal);
            ztgoalleave::COMPLETE.hooked()(goal);
        },
        "assert(one('guest_left').id == leaver_id)",
    );
}

fn check_exhibits(failures: &mut Vec<String>) {
    // The habitat made below takes tiles from the land outside the exhibits, which removing it does not give back.
    let snapshot = HabitatGridSnapshot::capture();
    let manager = globals().zthabitatmgr_ptr() as *const u32;
    let tile = unsafe { GET_ZOO_ENTRANCE_TILE.hooked()(manager) } as u32;
    let raw = unsafe { OPERATOR_NEW.original()(0x178) } as u32;
    if tile == 0 || raw == 0 {
        failures.push("no habitat could be made".to_string());
        return;
    }
    let habitat = unsafe { zthabitat::CONSTRUCTOR.hooked()(raw as *const u32, tile as *const u32, false) } as u32;
    let name = VanillaString::from_bytes(b"Event Exhibit");
    // SAFETY: the habitat was just constructed.
    unsafe { ref_from_memory::<ZTHabitat>(habitat) }.set_name(name.as_ptr() as u32);
    expect(
        failures,
        "a new exhibit",
        |_| globals().zthabitatmgr().add_habitat(habitat),
        "local e = one('exhibit_created').exhibit
        assert(e:exists() and e:name() == 'Event Exhibit')",
    );
    expect(
        failures,
        "an exhibit removed",
        |_| unsafe { REMOVE_HABITAT_0.hooked()(manager, habitat as *const i32) },
        "assert(one('exhibit_removed').name == 'Event Exhibit')
        none('exhibit_created')",
    );
    snapshot.restore(failures);
    expect(
        failures,
        "a fence",
        |failures| check(failures, "breaking", "fence:break_down() fence:break_down()"),
        "assert(one('fence_broke').fence == fence)",
    );
    check(failures, "repairing", "fence:repair()");
}

/// Renaming by script, and by the name box of the animal panel.
fn check_renaming(failures: &mut Vec<String>) {
    expect(
        failures,
        "renaming an animal",
        |failures| check(failures, "set_name", "animal:set_name('Event Name') animal:set_name('Event Name')"),
        "local e = one('renamed')
        assert(e.entity == animal and e.exhibit == nil)",
    );
    expect(
        failures,
        "renaming an exhibit",
        |failures| check(failures, "set_name", "home:set_name('Event Home') home:set_name('Event Home')"),
        "local e = one('renamed')
        assert(e.exhibit == home and e.entity == nil)",
    );
    let animal = address(failures, "animal");
    if animal == 0 {
        return;
    }
    unsafe { SET_SELECTED_ENTITY_0.hooked()(crate::bfuimgr::map_view() as *const u32, animal as *const u32, true) };
    let silent = VanillaString::from_bytes(b"Silently Named");
    // SAFETY: the address is a live entity's, and the slot copies the string.
    let set_name = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *const u32)>(animal, 0x1c) };
    unsafe { set_name(animal, silent.as_ptr()) };
    expect(
        failures,
        "the name box",
        |failures| {
            unsafe { CHANGE_ANIMAL_NAME.hooked()() };
            if object_bytes(animal + ENTITY_NAME) == b"Silently Named" {
                failures.push("the name box did not rename the animal".to_string());
            }
        },
        "assert(one('renamed').entity == animal)",
    );
}

/// Research, an award and a scenario goal.
fn check_progress(failures: &mut Vec<String>) {
    if let Some((_, name)) = unfinished_program() {
        check(failures, "the program's name", &format!("program = [==[{name}]==]"));
        expect(
            failures,
            "research",
            |failures| check(failures, "completing", "zoo.complete_research(program) zoo.complete_research(program)"),
            "assert(one('research_completed').name == program)",
        );
    } else {
        failures.push("the zoo has no research".to_string());
    }

    let manager = (base() + AWARD_MGR_RVA) as *const u32;
    let earned = earned_awards();
    // SAFETY: the award manager is a global of the game.
    let unearned = (1..1000).find(|&award| unsafe { openzt_detour::generated::ztawardmgr::GET_AWARD.vanilla()(manager, award) } != 0 && !earned.contains(&award));
    if let Some(award) = unearned {
        expect(
            failures,
            "an award",
            // The test build leaves the award manager's `addAward` to the game, so the port is called directly.
            |_| {
                crate::ztawardmgr::add_award(award);
                crate::ztawardmgr::add_award(award);
            },
            &format!("assert(one('award_granted').award == {award})"),
        );
    } else {
        failures.push("the zoo has every award, or there are none".to_string());
    }

    let scenario: u32 = crate::ztscenario::eval::scenario_mgr();
    let goals = scenario + SCENARIO_GOALS;
    let count = |goals: u32| (get_from_memory::<u32>(goals + 4) - get_from_memory::<u32>(goals)) / 4;
    let before = count(goals);
    let mut goal = FakeObject::<class::ZtScenarioSimpleGoal>::new();
    goal[0] = base() + crate::ztscenario::goals::SIMPLE_GOAL_VTABLE_RVA;
    let goal = goal.as_mut_ptr() as u32;
    let set_state = |state: i32| {
        // SAFETY: the goal has a simple goal's vtable, and no trigger.
        let set = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(goal, 0xc) };
        unsafe { set(goal, state) };
    };
    unsafe { ADD_GOAL.hooked()(scenario as *const u32, goal as *const std::ffi::c_void) };
    expect(
        failures,
        "a scenario goal",
        |_| {
            set_state(1);
            set_state(1);
            set_state(0);
        },
        "assert(#seen.goal_changed == 2, `{#seen.goal_changed} events`)
        local done, undone = table.unpack(seen.goal_changed)
        assert(done.goal >= 1 and done.goal == undone.goal and done.state == 1 and undone.state == 0, `goal {done.goal}`)",
    );
    save_to_memory(goals + 4, get_from_memory::<u32>(goals) + before * 4);
}

/// The show of the test zoo's show tank: started, run to its end, stopped, and lost with its exhibit.
fn check_show(failures: &mut Vec<String>) {
    let Some((habitat, info)) = find_real_show_tank_habitat() else {
        failures.push("the zoo has no filled show tank".to_string());
        return;
    };
    let show = info + 4;
    let name = decode_game_text(&object_bytes(habitat + std::mem::offset_of!(ZTHabitat, exhibit_name) as u32));
    check(failures, "the show's exhibit", &format!("stage = [==[{name}]==]"));
    let mut status = 0;
    expect(
        failures,
        "a show starting",
        |failures| {
            status = unsafe { START.hooked()(show as *const u32) };
            if status != 0 || get_from_memory::<u8>(show + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STARTED)) == 0 {
                failures.push(format!("the show did not start: {status}"));
            }
        },
        "assert(one('show_started').exhibit:name() == stage)",
    );
    expect(
        failures,
        "a show running its course",
        |_| unsafe {
            // With no performer's script left, the next run stops the show.
            CLEAR_SHOW_SCRIPT_STATES.hooked()(show as *const u32);
            RUN.hooked()(show as *const u32);
        },
        "local e = one('show_ended')
        assert(e.exhibit:name() == stage and e.aborted == false)",
    );
    expect(
        failures,
        "a show stopped",
        |_| {
            save_to_memory(show + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STARTED), 1u8);
            unsafe {
                STOP_1.hooked()(show as *const u32);
                STOP_1.hooked()(show as *const u32);
            }
        },
        "assert(one('show_ended').aborted == true)",
    );
    expect(
        failures,
        "a show cut short by its exhibit's removal",
        |_| {
            save_to_memory(show + (crate::ztshow::layout::show_offsets::STATE + crate::ztshow::layout::state_offsets::STARTED), 1u8);
            unsafe { REMOVE_HABITAT_0.hooked()(globals().zthabitatmgr_ptr() as *const u32, habitat as *const i32) };
        },
        "assert(one('show_ended').aborted == true)
        assert(one('exhibit_removed').name == stage)",
    );
}

/// A loaded zoo and a new game raise only `zoo_loaded`, whatever setting them up does.
fn check_loading(failures: &mut Vec<String>) {
    let only_loaded = "one('zoo_loaded')
        for _, name in names do
            if name ~= 'zoo_loaded' then none(name) end
        end";
    let load = |failures: &mut Vec<String>| {
        if !run_load_live_zoo(&mut None) {
            failures.push("the test zoo did not reload".to_string());
        }
        set_running(1);
    };
    expect(failures, "loading", load, only_loaded);
    // Setting a game up reads every type again, which has to come before the event.
    check(
        failures,
        "a type set on loading",
        "kind = zoo.types('building')[1]
        upkeep = kind:get('upkeep')
        zoo.on('zoo_loaded', function() kind:set('upkeep', upkeep + 7) end)",
    );
    expect(failures, "a new game", |_| unsafe { START_NEW_GAME.hooked()(c"freeform/beach.scn".as_ptr(), 75_000) }, only_loaded);
    check(failures, "the type after a new game", "assert(kind:get('upkeep') == upkeep + 7, kind:get('upkeep'))");
}

pub(crate) fn run_scripting_gameplay_events_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_GAMEPLAY_EVENTS_LIVE";
    let mut failures = Vec::new();
    failures.extend(sources::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not detoured")));

    let was_running = set_running(1);
    let accumulated = tick_accumulators().map(|address| (address, get_from_memory::<u32>(address)));
    reset_console();
    prepare_subjects(&mut failures);
    check(&mut failures, "registering handlers", &format!("{} {SETUP}", declared_payloads()));
    if failures.is_empty() {
        check_money(&mut failures);
        check_building(&mut failures);
        check_donations(&mut failures);
        check_animals(&mut failures);
        check_sickness(&mut failures);
        check_removals(&mut failures);
        check_guests(&mut failures);
        check_exhibits(&mut failures);
        check_renaming(&mut failures);
        check_progress(&mut failures);
        check_show(&mut failures);
        check_loading(&mut failures);
        check(&mut failures, "the payloads", "assert(#misshapen == 0, table.concat(misshapen, '; '))");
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
