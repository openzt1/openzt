//! Where gameplay events come from. The ports call these as something happens; the functions nothing else needs ported
//! are detoured here. Each records only what happens to the live game's own objects, so a copy of one, or a game that is
//! not running, raises nothing. The queue drops what is recorded while a zoo is loaded or torn down.

use std::cell::Cell;

use openzt_detour::generated::{
    ztmapview::{PLACE_ENTITY_ON_MAP, UNDO_LAST_ACTION_0},
    standalone::{CHANGE_ANIMAL_NAME, CHANGE_GUEST_NAME, CHANGE_HABITAT_NAME, CHANGE_NCBUILDING_NAME},
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::events::{self, game_running, Event, Field};
use super::exhibits;
use super::handles::{self, class_of_entity, EntityType, ENTITY_ID, ENTITY_TYPE};
use crate::encoding_utils::decode_game_text;
use crate::globals::{get_module_base, globals};
use crate::util::{get_from_memory, ref_from_memory};
use crate::vanilla_string::object_bytes;
use crate::zthabitatmgr::ZTHabitat;
use crate::ztunit::unit_offsets;

const ENTITY_NAME: u32 = 0x108;
const ANIMAL_DYING: u32 = 0x3a6;
const ANIMAL_HOME_GATE_TILE: u32 = 0x3b4;
const ANIMAL_MATE_ID: u32 = 0x2e8;
const TILE_POSITION: u32 = 0x34;
const HABITAT_NAME: u32 = std::mem::offset_of!(ZTHabitat, exhibit_name) as u32;
const SHOW_OF_SHOW_INFO: u32 = 0x4;
const SHOW_INFO_OF_SHOW: u32 = 0x10;
const SHOW_INFO_HABITAT: u32 = 0xa0;
const SHOW_STARTED: u32 = 0x1f;
const ZOO_STATUS: u32 = 0x10;
/// The habitat whose information panel is open.
const PANEL_HABITAT_RVA: u32 = 0x0023_915c;

/// Unnamed in `generated.rs`: the name boxes of the staff, helicopter, commerce building and tank filter panels.
const CHANGE_STAFF_NAME: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef::new(0x0061_847c);
const CHANGE_HELI_NAME: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef::new(0x0061_615a);
const CHANGE_CBUILDING_NAME: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef::new(0x0061_750f);
const CHANGE_FILTER_NAME: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef::new(0x0061_6076);

/// What the map view is doing while money is spent on it.
#[derive(Debug, Clone, Copy, Default)]
struct Spending {
    /// Undoing places and removes things the player does not thereby build or buy.
    undoing: bool,
    placing: bool,
    built: f32,
    bought: f32,
}

thread_local! {
    static SPENDING: Cell<Spending> = const { Cell::new(Spending { undoing: false, placing: false, built: 0.0, bought: 0.0 }) };
    /// The exhibit a donation is being made to.
    static DONOR: Cell<u32> = const { Cell::new(0) };
    /// What the player has been paid back in the removal under way.
    static REFUND: Cell<f32> = const { Cell::new(0.0) };
    /// The show whose performers are all through their scripts, while it is stopped.
    static COMPLETING: Cell<u32> = const { Cell::new(0) };
}

/// Puts a thread-local cell back as it was when dropped.
pub(crate) struct Restore<T: Copy + 'static>(&'static std::thread::LocalKey<Cell<T>>, T);

impl<T: Copy> Drop for Restore<T> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

fn recording() -> bool {
    // Unit tests have no game to read.
    !cfg!(test) && cfg!(feature = "experimental") && game_running()
}

/// The ID of the entity at `entity`, if it is one of the live world's that scripts see.
fn live_id(entity: u32) -> Option<u32> {
    if !recording() || entity == 0 {
        return None;
    }
    // Looked up before its type is read, which a fake of a test may not have.
    let id = get_from_memory(entity + ENTITY_ID);
    (handles::find_entity(id) == entity && class_of_entity(entity).is_some()).then_some(id)
}

/// The ID of the live entity at the address `entity`, without reading what may have been destroyed.
fn id_in_world(entity: u32) -> Option<u32> {
    handles::all_entities().any(|(found, _)| found == entity).then(|| get_from_memory(entity + ENTITY_ID))
}

fn is_removed(unit: u32) -> bool {
    get_from_memory::<u8>(unit + unit_offsets::REMOVED_FLAG) != 0
}

fn is_live_zoo_status(zoo_status: u32) -> bool {
    recording() && zoo_status == globals().ztgamemgr_ptr() as u32 + ZOO_STATUS
}

fn is_live_habitat_mgr(manager: u32) -> bool {
    recording() && manager == globals().zthabitatmgr_ptr() as u32
}

/// The identity of the live exhibit at `habitat`.
fn live_exhibit(habitat: u32) -> Option<u32> {
    if !recording() || habitat == 0 || globals().zthabitatmgr_ptr().is_null() {
        return None;
    }
    let exhibits = globals().zthabitatmgr().exhibit_array();
    let found = (0..exhibits.len()).any(|index| exhibits.get_ptr(index) == habitat);
    (found && exhibits::is_exhibit(habitat)).then(|| exhibits::handle_of(habitat).identity)
}

fn record_entity(name: &'static str, key: &'static str, entity: u32) {
    if let Some(id) = live_id(entity) {
        events::push(Event::new(name, [(key, Field::Entity(id))]));
    }
}

pub(crate) fn day_started(game_mgr: u32, (year, month, day): (u16, u16, u16)) {
    if recording() && game_mgr == globals().ztgamemgr_ptr() as u32 {
        events::push(Event::new(events::DAY_STARTED, [("date", Field::Date(year, month, day))]));
    }
}

/// `zoo_status` has recorded `change` to the cash, under the finance report's category `reason`.
pub(crate) fn money_changed(zoo_status: u32, change: f32, reason: &'static str) {
    if change != 0.0 && is_live_zoo_status(zoo_status) {
        events::push(Event::new(events::MONEY_CHANGED, [("amount", Field::Number(change.into())), ("reason", Field::Text(reason.into()))]));
    }
}

/// Runs `change`, which changes the cash without the finance report, and reports what it changed it by. `mod_id` is the
/// script's which asked for it.
pub(crate) fn changing_cash(reason: &'static str, mod_id: Option<&str>, change: impl FnOnce()) {
    if !recording() {
        return change();
    }
    let cash = || globals().ztgamemgr().cash();
    let before = cash();
    change();
    let amount = cash() - before;
    if amount != 0.0 {
        let fields = [("amount", Field::Number(amount.into())), ("reason", Field::Text(reason.into()))];
        let mod_id = mod_id.map(|mod_id| ("mod", Field::Text(mod_id.into())));
        events::push(Event::new(events::MONEY_CHANGED, fields.into_iter().chain(mod_id)));
    }
}

/// Makes donations recorded until the guard drops ones to the exhibit at `habitat`.
pub(crate) fn donating_to(habitat: u32) -> Restore<u32> {
    Restore(&DONOR, DONOR.replace(habitat))
}

pub(crate) fn donation_made(zoo_status: u32, amount: f32) {
    if amount > 0.0 && is_live_zoo_status(zoo_status) {
        let exhibit = live_exhibit(DONOR.get()).map(|exhibit| ("exhibit", Field::Exhibit(exhibit)));
        events::push(Event::new(events::DONATION_MADE, [("amount", Field::Number(amount.into()))].into_iter().chain(exhibit)));
    }
}

fn player_built(entity: Option<u32>, cost: f32) {
    let entity = entity.map(|id| ("entity", Field::Entity(id)));
    events::push(Event::new(events::PLAYER_BUILT, [("cost", Field::Number(cost.into()))].into_iter().chain(entity)));
}

/// Construction has been charged to `zoo_status`. Outside [`placing`] it built nothing that is an entity: terrain, a
/// tank's walls, a moved gate.
pub(crate) fn construction_spent(zoo_status: u32, amount: f32) {
    if amount == 0.0 || !is_live_zoo_status(zoo_status) {
        return;
    }
    let mut spending = SPENDING.get();
    if spending.undoing {
    } else if spending.placing {
        spending.built += amount;
        SPENDING.set(spending);
    } else if amount > 0.0 {
        player_built(None, amount);
    }
}

/// An animal has been charged to `zoo_status`.
pub(crate) fn animal_spent(zoo_status: u32, amount: f32) {
    let mut spending = SPENDING.get();
    if spending.placing && is_live_zoo_status(zoo_status) {
        spending.bought += amount;
        SPENDING.set(spending);
    }
}

/// `zoo_status` has paid `amount` back for something taken out of the zoo.
pub(crate) fn refunded(zoo_status: u32, amount: f32) {
    if is_live_zoo_status(zoo_status) {
        REFUND.set(REFUND.get() + amount);
    }
}

/// Runs a removal of `entity` by the player, reporting it as sold if money came back for it and as removed if none did.
/// Nothing is reported where the player declines to go on, or for what an undo removes.
pub(crate) fn player_removing(entity: u32, remove: impl FnOnce()) {
    let Some(id) = live_id(entity).filter(|_| !SPENDING.get().undoing) else { return remove() };
    // Read first: removing a gate makes its type that of a plain fence.
    let entity_type = EntityType::of(get_from_memory(entity + ENTITY_TYPE));
    let outer = REFUND.replace(0.0);
    remove();
    let refund = REFUND.replace(outer);
    if handles::find_entity(id) == entity {
        return;
    }
    let fields = [("id", Field::Integer(id.into())), ("type", Field::Type(entity_type))];
    events::push(match refund > 0.0 {
        true => Event::new(events::PLAYER_SOLD, fields.into_iter().chain([("refund", Field::Number(refund.into()))])),
        false => Event::new(events::PLAYER_REMOVED, fields),
    });
}

/// Runs the map view's placing of `entity`, and reports what was paid for it.
fn placing(entity: u32, place: impl FnOnce() -> *const i32) -> *const i32 {
    let outer = SPENDING.get();
    SPENDING.set(Spending { undoing: outer.undoing, placing: true, built: 0.0, bought: 0.0 });
    let placed = place();
    let spent = SPENDING.replace(outer);
    if !spent.undoing && (spent.built > 0.0 || spent.bought > 0.0) {
        // A fence or path put on another changes that one and destroys its own, and the other is what is returned.
        let id = id_in_world(entity).or_else(|| id_in_world(placed as u32));
        if spent.bought > 0.0
            && let Some(id) = id
        {
            events::push(Event::new(events::ANIMAL_BOUGHT, [("animal", Field::Entity(id)), ("cost", Field::Number(spent.bought.into()))]));
        }
        if spent.built > 0.0 {
            player_built(id, spent.built);
        }
    }
    placed
}

fn undoing() -> Restore<Spending> {
    let outer = SPENDING.get();
    SPENDING.set(Spending { undoing: true, ..outer });
    Restore(&SPENDING, outer)
}

/// `baby` has been born of `father` and the mate the game records for it, or laid as an egg.
pub(crate) fn animal_born(baby: u32, father: u32, egg: bool) {
    let Some(id) = live_id(baby) else { return };
    let mother = handles::find_entity(get_from_memory(father + ANIMAL_MATE_ID));
    let parent = live_id(mother).or_else(|| live_id(father)).map(|parent| ("parent", Field::Entity(parent)));
    let name = if egg { events::EGG_LAID } else { events::ANIMAL_BORN };
    events::push(Event::new(name, [("animal", Field::Entity(id))].into_iter().chain(parent)));
}

pub(crate) fn egg_hatched(animal: u32) {
    record_entity(events::EGG_HATCHED, "animal", animal);
}

pub(crate) fn animal_grew_up(animal: u32) {
    record_entity(events::ANIMAL_GREW_UP, "animal", animal);
}

pub(crate) fn animal_fell_sick(animal: u32) {
    record_entity(events::ANIMAL_FELL_SICK, "animal", animal);
}

/// `animal`, which had escaped, is boxed or inside an exhibit again.
pub(crate) fn animal_recaptured(animal: u32) {
    record_entity(events::ANIMAL_RECAPTURED, "animal", animal);
}

/// Called before `animal` is marked dying or removed by a death, which is reported the first time only.
pub(crate) fn animal_dying(animal: u32) {
    if live_id(animal).is_some()
        && class_of_entity(animal) == Some("animal")
        && get_from_memory::<u8>(animal + ANIMAL_DYING) == 0
        && !is_removed(animal)
    {
        record_entity(events::ANIMAL_DIED, "animal", animal);
    }
}

/// The exhibit it escaped from is the one inside its home gate.
pub(crate) fn animal_escaped(animal: u32) {
    let Some(id) = live_id(animal) else { return };
    let gate: u32 = get_from_memory(animal + ANIMAL_HOME_GATE_TILE);
    let home = (gate != 0 && !globals().zthabitatmgr_ptr().is_null())
        .then(|| {
            let [x, y]: [i32; 2] = get_from_memory(gate + TILE_POSITION);
            globals().zthabitatmgr().get_habitat_ptr(x, y)
        })
        .and_then(live_exhibit)
        .map(|exhibit| ("exhibit", Field::Exhibit(exhibit)));
    events::push(Event::new(events::ANIMAL_ESCAPED, [("animal", Field::Entity(id))].into_iter().chain(home)));
}

pub(crate) fn guest_arrived(guest: u32) {
    record_entity(events::GUEST_ARRIVED, "guest", guest);
}

/// Called before `unit` is removed for having left the zoo, which only a guest's doing so is reported.
pub(crate) fn unit_leaving(unit: u32) {
    if let Some(id) = live_id(unit)
        && class_of_entity(unit) == Some("guest")
        && !is_removed(unit)
    {
        events::push(Event::new(events::GUEST_LEFT, [("id", Field::Integer(id.into()))]));
    }
}

/// `guest` has paid `amount` at `building`.
pub(crate) fn purchase_made(guest: u32, building: u32, amount: f32) {
    if amount > 0.0
        && let (Some(guest_id), Some(building_id)) = (live_id(guest), live_id(building))
    {
        let fields = [("guest", Field::Entity(guest_id)), ("building", Field::Entity(building_id)), ("amount", Field::Number(amount.into()))];
        events::push(Event::new(events::PURCHASE_MADE, fields));
    }
}

pub(crate) fn exhibit_created(manager: u32, habitat: u32) {
    if is_live_habitat_mgr(manager)
        && let Some(exhibit) = live_exhibit(habitat)
    {
        events::push(Event::new(events::EXHIBIT_CREATED, [("exhibit", Field::Exhibit(exhibit))]));
    }
}

/// Called while the exhibit at `habitat` can still be read.
pub(crate) fn exhibit_removing(manager: u32, habitat: u32) {
    if is_live_habitat_mgr(manager) && exhibits::is_exhibit(habitat) {
        let name = decode_game_text(&object_bytes(habitat + HABITAT_NAME));
        events::push(Event::new(events::EXHIBIT_REMOVED, [("name", Field::Text(name))]));
    }
}

pub(crate) fn fence_broke(fence: u32) {
    record_entity(events::FENCE_BROKE, "fence", fence);
}

fn show_habitat(show: u32) -> u32 {
    match get_from_memory::<u32>(show + SHOW_INFO_OF_SHOW) {
        0 => 0,
        info => get_from_memory(info + SHOW_INFO_HABITAT),
    }
}

pub(crate) fn show_started(show: u32) {
    if recording()
        && let Some(exhibit) = live_exhibit(show_habitat(show))
    {
        events::push(Event::new(events::SHOW_STARTED, [("exhibit", Field::Exhibit(exhibit))]));
    }
}

fn record_show_end(exhibit: u32, aborted: bool) {
    events::push(Event::new(events::SHOW_ENDED, [("exhibit", Field::Exhibit(exhibit)), ("aborted", Field::Flag(aborted))]));
}

/// Makes the end of `show`, until the guard drops, that of a show which has run its course.
pub(crate) fn completing_show(show: u32) -> Restore<u32> {
    Restore(&COMPLETING, COMPLETING.replace(show))
}

/// Called before `show` is reset, which ends it if it is running.
pub(crate) fn show_resetting(show: u32) {
    if recording()
        && get_from_memory::<u8>(show + SHOW_STARTED) != 0
        && let Some(exhibit) = live_exhibit(show_habitat(show))
    {
        record_show_end(exhibit, COMPLETING.get() != show);
    }
}

/// Called before the exhibit at `habitat` discards its show, running or not, without resetting it: it is being destroyed
/// or is no longer a show exhibit.
pub(crate) fn show_discarded(habitat: u32) {
    if !recording() || !exhibits::is_exhibit(habitat) {
        return;
    }
    // SAFETY: the address is a live habitat's.
    let info = unsafe { ref_from_memory::<ZTHabitat>(habitat) }.zt_show_info_ptr;
    if info != 0 && get_from_memory::<u8>(info + SHOW_OF_SHOW_INFO + SHOW_STARTED) != 0 {
        record_show_end(exhibits::handle_of(habitat).identity, true);
    }
}

/// The research `program`, named as it is displayed, has taken effect.
pub(crate) fn research_completed(program: &crate::ztresearch::ZTResearchProgram) {
    if !recording() || globals().ztresearchmgr_ptr().is_null() {
        return;
    }
    let manager = globals().ztresearchmgr();
    let mut programs = manager.branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs());
    if programs.any(|known| std::ptr::eq(known, program)) {
        let name = decode_game_text(&program.cached_name.bytes());
        events::push(Event::new(events::RESEARCH_COMPLETED, [("name", Field::Text(name))]));
    }
}

pub(crate) fn award_granted(award: i32) {
    if recording() {
        events::push(Event::new(events::AWARD_GRANTED, [("award", Field::Integer(award.into()))]));
    }
}

pub(crate) fn goal_changed(goal: u32, state: i32) {
    if recording()
        && let Some(number) = crate::ztscenario::state::simple_goal_number(goal)
    {
        let fields = [("goal", Field::Integer(number.into())), ("state", Field::Integer(state.into()))];
        events::push(Event::new(events::GOAL_CHANGED, fields));
    }
}

/// Runs `rename`, reporting it if it changes the name of the entity at `entity`.
pub(crate) fn renaming_entity(entity: u32, rename: impl FnOnce()) {
    let name = || object_bytes(entity + ENTITY_NAME);
    let before = live_id(entity).map(|id| (id, name()));
    rename();
    if let Some((id, before)) = before
        && name() != before
    {
        events::push(Event::new(events::RENAMED, [("entity", Field::Entity(id))]));
    }
}

/// [`renaming_entity`] for the exhibit at `habitat`.
pub(crate) fn renaming_exhibit(habitat: u32, rename: impl FnOnce()) {
    let name = || object_bytes(habitat + HABITAT_NAME);
    let before = live_exhibit(habitat).map(|exhibit| (exhibit, name()));
    rename();
    if let Some((exhibit, before)) = before
        && name() != before
    {
        events::push(Event::new(events::RENAMED, [("exhibit", Field::Exhibit(exhibit))]));
    }
}

/// Runs a panel's name box, which renames the selected entity.
fn renaming_selected(rename: impl FnOnce()) {
    renaming_entity(crate::bfuimgr::selected_entity(), rename);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(PLACE_ENTITY_ON_MAP)]
    unsafe extern "thiscall" fn place_entity_on_map(this: *const u32, entity: *const u32, cost: f32, no_undo: i32) -> *const i32 {
        // SAFETY: the arguments are the caller's.
        let placed = placing(entity as u32, || unsafe { PLACE_ENTITY_ON_MAP_DETOUR.call(this, entity, cost, no_undo) });
        crate::roofs::entity_placed(entity as u32, placed as u32);
        placed
    }

    #[detour(UNDO_LAST_ACTION_0)]
    unsafe extern "thiscall" fn undo_last_action(this: *const u32) {
        let _undoing = undoing();
        unsafe { UNDO_LAST_ACTION_0_DETOUR.call(this) };
    }

    #[detour(CHANGE_HABITAT_NAME)]
    unsafe extern "stdcall" fn change_habitat_name() {
        let habitat = get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + PANEL_HABITAT_RVA);
        renaming_exhibit(habitat, || unsafe { CHANGE_HABITAT_NAME_DETOUR.call() });
    }

    #[detour(CHANGE_ANIMAL_NAME)]
    unsafe extern "stdcall" fn change_animal_name() {
        renaming_selected(|| unsafe { CHANGE_ANIMAL_NAME_DETOUR.call() });
    }

    #[detour(CHANGE_GUEST_NAME)]
    unsafe extern "cdecl" fn change_guest_name(argument: u8) {
        renaming_selected(|| unsafe { CHANGE_GUEST_NAME_DETOUR.call(argument) });
    }

    #[detour(CHANGE_NCBUILDING_NAME)]
    unsafe extern "cdecl" fn change_ncbuilding_name(argument: u8) {
        renaming_selected(|| unsafe { CHANGE_NCBUILDING_NAME_DETOUR.call(argument) });
    }

    #[detour(CHANGE_STAFF_NAME)]
    unsafe extern "cdecl" fn change_staff_name() {
        renaming_selected(|| unsafe { CHANGE_STAFF_NAME_DETOUR.call() });
    }

    #[detour(CHANGE_HELI_NAME)]
    unsafe extern "cdecl" fn change_heli_name() {
        renaming_selected(|| unsafe { CHANGE_HELI_NAME_DETOUR.call() });
    }

    #[detour(CHANGE_CBUILDING_NAME)]
    unsafe extern "cdecl" fn change_cbuilding_name() {
        renaming_selected(|| unsafe { CHANGE_CBUILDING_NAME_DETOUR.call() });
    }

    #[detour(CHANGE_FILTER_NAME)]
    unsafe extern "cdecl" fn change_filter_name() {
        renaming_selected(|| unsafe { CHANGE_FILTER_NAME_DETOUR.call() });
    }
}

pub(crate) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise scripting event detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
