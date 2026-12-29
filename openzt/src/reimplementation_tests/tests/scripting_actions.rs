//! The actions of the scripting API against the loaded test zoo: money, the status writers, messages, names, thoughts,
//! random numbers, awards, research and new entities, from the console, from handlers and from a mod.

use std::time::Duration;

use openzt_detour::generated::ztawardmgr::GET_AWARD;

use super::scripting_changes::{check, prepare_subjects, set_running, simulate, tick_accumulators, DAY_MS};
use crate::encoding_utils::decode_game_text;
use crate::game_rand;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo;
use crate::reimplementation_tests::display_message_recorder;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::sim_script::{load_zoo_file, save_zoo_file};
use crate::scripting::{events, execute_within, mod_scripts, reset_console, text::load_test_messages};
use crate::string_ids;
use crate::util::{get_from_memory, save_to_memory};

const MESSAGES: &str = "greeting = Hello { $name }\nplain = A plain thought\nname = Scripted Name\nexhibit-name = Scripted Exhibit\n";
const THOUGHT_KEY: &str = "live.actions:script/plain";
const GAME_MGR_RVA: u32 = 0x0023_8048;
/// `ZooStatus` in the game manager, its most guests and its total of donations.
const ZOO_STATUS: u32 = 0x10;
const MAX_GUESTS: u32 = 0x68;
const TOTAL_DONATIONS: u32 = 0x10f4;
const SEED_RVA: u32 = 0x0023_8060;
const AWARD_MGR_RVA: u32 = 0x0023_90e8;
/// The vector of earned award ids in the game's award manager.
const AWARD_MGR_EARNED: u32 = 0xc;

fn zoo_status() -> u32 {
    get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + GAME_MGR_RVA) + ZOO_STATUS
}

/// What `code` returns, or a failure.
fn value(failures: &mut Vec<String>, what: &str, code: &str) -> String {
    execute_within(&format!("zoo = require('@openzt') {code}"), Duration::from_secs(60)).unwrap_or_else(|e| {
        failures.push(format!("{what}: {e}"));
        String::new()
    })
}

fn check_money(failures: &mut Vec<String>) {
    let donated: f32 = get_from_memory(zoo_status() + TOTAL_DONATIONS);
    check(
        failures,
        "cash",
        "local cash = zoo.cash
        local before = cash.balance()
        cash.add(1000)
        assert(math.abs(cash.balance() - before - 1000) <= 1, `{cash.balance()} after adding to {before}`)
        cash.set_balance(12345)
        assert(cash.balance() == 12345, cash.balance())
        cash.add(-45)
        assert(cash.balance() == 12300, cash.balance())
        cash.donate(100)
        assert(cash.balance() == 12400, cash.balance())
        raises('not negative', cash.donate, -1)
        raises('not an amount of money', cash.add, 0 / 0)
        raises('not an amount of money', cash.set_balance, 1e39)",
    );
    let now: f32 = get_from_memory(zoo_status() + TOTAL_DONATIONS);
    if now - donated != 100.0 {
        failures.push(format!("the donations went from {donated} to {now}, not up by 100"));
    }
}

fn check_status(failures: &mut Vec<String>) {
    check(
        failures,
        "the status writers",
        "local s = zoo.status
        s.set_max_guests(7)
        assert(s.max_guests() == 7, s.max_guests())
        raises('not negative', s.set_max_guests, -1)
        s.set_admission_price(7.5)
        assert(s.admission_price() == 7.5, s.admission_price())
        s.set_admission_price(1e6)
        local high = s.admission_price()
        assert(high > 7.5 and high < 1e6, high)
        s.set_admission_price(-5)
        assert(s.admission_price() >= 0 and s.admission_price() < 7.5, s.admission_price())",
    );
}

fn check_messages(failures: &mut Vec<String>) {
    display_message_recorder::begin_capture();
    check(
        failures,
        "messages",
        "zoo.message(zoo.text('live.actions:greeting', { name = 'Zoo' }), { priority = 'high' })
        zoo.message('from the console')
        zoo.message('quiet', { priority = 'low' })
        raises('a priority is', zoo.message, 'x', { priority = 'urgent' })
        raises('expected a text', zoo.message, 42)",
    );
    let shown: Vec<(String, i32)> = display_message_recorder::end_capture().into_iter().map(|(text, priority, _, _)| (text, priority)).collect();
    let expected = [("Hello Zoo".to_string(), 5), ("from the console".to_string(), 3), ("quiet".to_string(), 0)];
    if shown != expected {
        failures.push(format!("the game was given {shown:?}, not {expected:?}"));
    }
    // And once to the game itself.
    check(failures, "a message shown", "zoo.message(zoo.text('live.actions:greeting', { name = 'again' }))");
}

fn check_names(failures: &mut Vec<String>) {
    check(
        failures,
        "names",
        "animal:set_name(zoo.text('live.actions:name'))
        assert(animal:name() == 'Scripted Name', animal:name())
        guest:set_name(zoo.text('live.actions:greeting', { name = 'Guest' }))
        assert(guest:name() == 'Hello Guest', guest:name())
        building:set_name('Console Named')
        assert(building:name() == 'Console Named', building:name())
        home:set_name(zoo.text('live.actions:exhibit-name'))
        assert(home:name() == 'Scripted Exhibit', home:name())
        raises('cannot be blank', animal.set_name, animal, '   ')
        raises('cannot be blank', home.set_name, home, '')",
    );
}

fn check_random(failures: &mut Vec<String>) {
    let seed_address = get_module_base("zoo.exe") as u32 + SEED_RVA;
    let seed: u32 = get_from_memory(seed_address);
    save_to_memory(seed_address, 1234u32);
    let drawn = value(failures, "a random number", "return zoo.random(10, 1009)");
    let expected = 10 + ((game_rand::advance(1234) >> 16) & 0x7fff) % 1000;
    if drawn != expected.to_string() || get_from_memory::<u32>(seed_address) != game_rand::advance(1234) {
        failures.push(format!("zoo.random gave {drawn}, not {expected} from the game's generator"));
    }
    check(
        failures,
        "random numbers",
        "local seen = {}
        for _ = 1, 500 do
            local n = zoo.random(1, 6)
            assert(n >= 1 and n <= 6 and n % 1 == 0, n)
            seen[n] = true
        end
        assert(#seen == 6, `only {#seen} of 6 numbers came up`)
        assert(zoo.random(3, 3) == 3)
        raises('no random number', zoo.random, 2, 1)",
    );
    save_to_memory(seed_address, seed);
}

/// The ids of the awards the zoo has, wherever they are kept.
pub(super) fn earned_awards() -> Vec<i32> {
    let vector = get_module_base("zoo.exe") as u32 + AWARD_MGR_RVA + AWARD_MGR_EARNED;
    let (begin, end): (u32, u32) = (get_from_memory(vector), get_from_memory(vector + 4));
    (begin..end).step_by(4).map(get_from_memory::<i32>).chain(crate::ztawardmgr::earned_ids()).collect()
}

/// Grants an award the zoo lacks and returns its id.
fn check_award(failures: &mut Vec<String>) -> Option<i32> {
    let manager = (get_module_base("zoo.exe") as u32 + AWARD_MGR_RVA) as *const u32;
    let earned = earned_awards();
    // The game's own catalogue: the test build leaves the award manager's lookups to it.
    // SAFETY: the award manager is a global of the game.
    let found = (1..1000).find(|&award| unsafe { GET_AWARD.vanilla()(manager, award) } != 0 && !earned.contains(&award));
    let Some(award) = found else {
        failures.push("the zoo has every award, or there are none".to_string());
        return None;
    };
    check(failures, "an award", &format!("zoo.grant_award({award}) zoo.grant_award({award}) raises('there is no award', zoo.grant_award, 99999)"));
    let times = earned_awards().into_iter().filter(|&id| id == award).count();
    if times != 1 {
        failures.push(format!("award {award} is earned {times} times"));
    }
    Some(award)
}

/// The id and name of a research program, left incomplete: the test zoo has finished its research.
pub(super) fn unfinished_program() -> Option<(i32, String)> {
    let manager = globals().ztresearchmgr_ptr();
    if manager.is_null() {
        return None;
    }
    let manager = globals().ztresearchmgr();
    let mut programs = manager.branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs());
    let program = programs.find(|program| program.target_cost() > 0.0)?;
    program.reset();
    Some((program.id(), decode_game_text(&program.cached_name.bytes())))
}

fn is_completed(program: i32) -> bool {
    globals().ztresearchmgr().get_program(program).is_some_and(|program| program.is_complete())
}

fn check_research(failures: &mut Vec<String>) -> Option<i32> {
    let Some((program, name)) = unfinished_program() else {
        failures.push("the zoo has no research".to_string());
        return None;
    };
    if is_completed(program) {
        failures.push(format!("`{name}` is still complete after a reset"));
    }
    check(
        failures,
        "research",
        &format!("zoo.complete_research([==[{name}]==]) raises('no research program', zoo.complete_research, 'no such program')"),
    );
    if !is_completed(program) {
        failures.push(format!("`{name}` is not complete"));
    }
    Some(program)
}

/// Spawns one entity of each kind of class the zoo has subjects of.
fn check_spawn(failures: &mut Vec<String>) {
    check(
        failures,
        "spawning",
        "local function around(t, reach)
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
        local function spawned(class, type, tiles)
            local count, cash = #zoo.entities(class), zoo.cash.balance()
            for _, tile in tiles do
                local ok, e = pcall(zoo.spawn, type, tile)
                assert(ok, `spawning a {class} {type}: {e}`)
                if e then
                    assert(e:class() == class and e:type() == type, `spawned a {e:class()} for a {class}`)
                    assert(#zoo.entities(class) == count + 1, `there are {#zoo.entities(class)} of {class}, not {count + 1}`)
                    assert(zoo.cash.balance() == cash, 'spawning cost money')
                    assert(math.abs(e:tile().x - tile.x) <= 1 and math.abs(e:tile().y - tile.y) <= 1, `it is not at {tile.x},{tile.y}`)
                    return e
                end
                assert(#zoo.entities(class) == count, `a refused {class} stayed`)
            end
            error(`no tile takes a {class}`)
        end
        local scenery
        for _, e in zoo.entities('scenery') do
            if e:type():get('deletable') then scenery = e:type() break end
        end
        assert(scenery, 'the zoo has no scenery')
        local shop
        for _, e in zoo.buildings() do
            if e:type():get('deletable') then shop = e break end
        end
        assert(shop, 'the zoo has no building which can be deleted')
        new = {
            animal = spawned('animal', animal:type(), home:tiles()),
            guest = spawned('guest', guest:type(), around(guest:tile(), 6)),
            keeper = spawned('keeper', keeper:type(), around(keeper:tile(), 6)),
            building = spawned('building', shop:type(), around(shop:tile(), 15)),
            scenery = spawned('scenery', scenery, around(guest:tile(), 15)),
        }
        assert(new.animal:exhibit() == home, 'the new animal is not in its exhibit')
        for class, tiles in {
            maintenance_worker = around(keeper:tile(), 6),
            tour_guide = around(keeper:tile(), 6),
            food = home:tiles(),
            rubble = around(guest:tile(), 15),
        } do
            local type = zoo.types(class)[1]
            assert(type, `there is no {class} type`)
            new[class] = spawned(class, type, tiles)
        end

        local outside = walker:tile()
        assert(walker:exhibit() == nil)
        assert(zoo.spawn(animal:type(), outside) == nil, 'an animal was spawned outside an exhibit')
        assert(zoo.spawn(guest:type(), { x = -1, y = -1 }) == nil)
        raises('cannot be spawned', zoo.spawn, fence:type(), outside)
        raises('cannot be spawned', zoo.spawn, zoo.types('path')[1], outside)
        raises('cannot be spawned', zoo.spawn, zoo.types('item')[1], outside)
        local permanent
        for _, t in zoo.types('scenery') do
            if not t:get('deletable') then permanent = t break end
        end
        assert(permanent, 'every scenery type can be deleted')
        raises('permanent', zoo.spawn, permanent, outside)",
    );
    simulate(DAY_MS);
    check(failures, "the new entities after a day", "for class, e in new do assert(e:exists(), `the new {class} is gone`) end");
}

/// The address of the guest the script calls `guest`.
fn guest_address(failures: &mut Vec<String>) -> (u32, u32) {
    let id: u32 = value(failures, "the guest's id", "return guest:id()").parse().unwrap_or(0);
    (id, globals().ztworldmgr().get_entity(id as i32, false) as u32)
}

/// The string ID of the guest's newest thought.
fn thought_of(id: u32) -> Option<u32> {
    globals().ztthoughtmgr().iter().find(|thought| thought.thinker_id() == id).map(|thought| thought.string_id())
}

/// A thought, and what the earlier checks changed, across a save and a load which has to find the thought's text again.
fn check_thought_and_persistence(failures: &mut Vec<String>, award: Option<i32>, program: Option<i32>) {
    check(
        failures,
        "a thought",
        "guest:think(zoo.text('live.actions:plain'))
        raises('cannot take arguments', guest.think, guest, zoo.text('live.actions:greeting', { name = 'x' }))
        raises('not a string', guest.think, guest, 'literal')
        raises('is for guest', guest.think, animal, zoo.text('live.actions:plain'))
        zoo.status.set_max_guests(4321)
        ids = {}
        for class, e in new do
            if e:exists() then ids[class] = e:id() end
        end
        ids.named_animal, ids.named_guest, ids.named_building = animal:id(), guest:id(), building:id()",
    );
    let (id, guest) = guest_address(failures);
    let before = thought_of(id);
    let text = before.and_then(string_ids::lookup);
    if guest == 0 || text.as_deref() != Some("A plain thought") {
        failures.push(format!("guest {id} thinks {before:?} {text:?}"));
    }

    // As in a session whose mods have not used the text yet.
    let path = std::env::temp_dir().join("openzt-scripting-actions.zoo");
    let saved = save_zoo_file(&path);
    string_ids::reassign(&[(THOUGHT_KEY, None)]);
    let reloaded = saved.and_then(|_| load_zoo_file(&path));
    let _ = std::fs::remove_file(&path);
    if let Err(e) = reloaded {
        failures.push(format!("saving and loading: {e}"));
    }
    set_running(1);

    let after = thought_of(id);
    let text = after.and_then(string_ids::lookup);
    if after == before || text.as_deref() != Some("A plain thought") {
        failures.push(format!("after loading, guest {id} thinks {after:?} {text:?}, from {before:?}"));
    }
    let loaded_max_guests: i32 = get_from_memory(zoo_status() + MAX_GUESTS);
    if loaded_max_guests != 4321 {
        failures.push(format!("after a load the most guests are {loaded_max_guests}, not those the script set"));
    }
    check(
        failures,
        "after loading",
        "for class, id in ids do assert(zoo.entity(id), `{class} {id} is gone`) end
        assert(zoo.entity(ids.named_animal):name() == 'Scripted Name')
        assert(zoo.entity(ids.named_guest):name() == 'Hello Guest')
        assert(zoo.entity(ids.named_building):name() == 'Console Named')
        assert(zoo.entity(ids.named_animal):exhibit():name() == 'Scripted Exhibit')",
    );
    if let Some(award) = award
        && !earned_awards().contains(&award)
    {
        failures.push(format!("award {award} was lost by saving and loading"));
    }
    if let Some(program) = program
        && !is_completed(program)
    {
        failures.push(format!("research program {program} was lost by saving and loading"));
    }
}

/// Actions made by handlers raise events of their own, which wait for the next tick.
fn check_handlers(failures: &mut Vec<String>) {
    events::clear();
    reset_console();
    check(
        failures,
        "registering handlers",
        "added = {}
        local function act(entity)
            local at = entity:tile()
            -- The tool may not drop a second guest where the first stands.
            for dx = -6, 6 do
                for dy = -6, 6 do
                    second = second or zoo.spawn(entity:type(), { x = at.x + dx, y = at.y + dy })
                end
            end
            assert(second, 'no second entity')
            entity:set_name(zoo.text('live.actions:name'))
            zoo.message(zoo.text('live.actions:greeting', { name = 'handler' }))
            zoo.cash.add(1)
            entity:remove()
        end
        zoo.on('entity_added', function(event)
            table.insert(added, event.entity)
            if #added == 1 then
                handled, failure = pcall(act, event.entity)
            end
        end)
        for _, g in zoo.guests() do
            first = zoo.spawn(g:type(), g:tile())
            if first then break end
        end
        assert(first, 'no guest could be spawned')",
    );
    events::deliver_all();
    check(failures, "the first tick", "assert(#added == 1, `{#added} events`) assert(handled, failure) assert(second:exists() and not first:exists(), 'the handler')");
    events::deliver_all();
    check(failures, "the second tick", "assert(#added == 2 and added[2] == second, `{#added} events`)");
    reset_console();
    events::clear();
}

/// A mod is refused literal strings, at startup and in its handlers, and shows its own text.
fn check_mods(failures: &mut Vec<String>) {
    load_test_messages("live.literal", "unused = Unused\n");
    load_test_messages("live.actor", "refused = Refused\n");
    let handler = "local zoo = require('@openzt')
        zoo.on('entity_added', function(event)
            local named = pcall(event.entity.set_name, event.entity, 'literal')
            local messaged = pcall(zoo.message, 'literal')
            local ok, e = pcall(zoo.message, 'literal')
            if not named and not messaged and string.find(tostring(e), 'zoo.text', 1, true) then
                event.entity:set_name(zoo.text('refused'))
            end
        end)";
    for (mod_id, main) in [("live.literal", "require('@openzt').message('literal')"), ("live.actor", handler)] {
        mod_scripts::queue(mod_id, [("scripts/main.luau", main.as_bytes())]);
    }
    mod_scripts::run_queued_within(Duration::from_secs(60));
    match mod_scripts::status("live.literal") {
        Some(Err(e)) if e.contains("zoo.text") => {}
        status => failures.push(format!("a mod showing a literal string: {status:?}")),
    }
    events::clear();
    check(
        failures,
        "an entity for the mod",
        "for _, g in zoo.guests() do
            seen = zoo.spawn(g:type(), g:tile())
            if seen then break end
        end",
    );
    events::deliver_all();
    check(failures, "the mod's handler", "assert(seen:name() == 'Refused', seen:name())");
    mod_scripts::unload("live.literal");
    mod_scripts::unload("live.actor");
}

pub(crate) fn run_scripting_actions_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_ACTIONS_LIVE";
    let mut failures = Vec::new();

    let was_running = set_running(1);
    let accumulated = tick_accumulators().map(|address| (address, get_from_memory::<u32>(address)));
    let max_guests: i32 = get_from_memory(zoo_status() + MAX_GUESTS);
    reset_console();
    load_test_messages("live.actions", MESSAGES);
    prepare_subjects(&mut failures);
    if failures.is_empty() {
        check_money(&mut failures);
        check_status(&mut failures);
        // Room for the guests spawned below.
        save_to_memory(zoo_status() + MAX_GUESTS, max_guests);
        check_messages(&mut failures);
        check_names(&mut failures);
        check_random(&mut failures);
        let award = check_award(&mut failures);
        let program = check_research(&mut failures);
        check_spawn(&mut failures);
        check_thought_and_persistence(&mut failures, award, program);
        check_handlers(&mut failures);
        check_mods(&mut failures);
    }

    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    save_to_memory(zoo_status() + MAX_GUESTS, max_guests);
    for (address, milliseconds) in accumulated {
        save_to_memory(address, milliseconds);
    }
    set_running(was_running);
    events::clear();
    reset_console();
    finish_test(test_name, failures, failure_log)
}
