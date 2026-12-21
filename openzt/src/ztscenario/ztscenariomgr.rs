//! `ZTScenarioMgr`: the shipped scenario manager (`GLOBAL_ZTScenarioMgr`), which extends [`super::manager`]'s `BFScenarioMgr`
//! and overrides `beginScenario`, `resumeScenario`, `prepareScenario` and `endScenario`.
//!
//! Layout is `BFScenarioMgr`'s (`0x4c` bytes); the one field this class adds to the picture is the `vector<BFConfigFile>` at
//! `+0x40`, one config per `extragoals` file, which only `prepareScenario` fills and the destructor empties. Once this port
//! fills it, the element array is a Rust-owned buffer tracked in [`crate::owned_strings`]; a vanilla-allocated buffer (from
//! before detours were installed or a test's vanilla pole) is still freed through vanilla's allocator.
//!
//! | Method | What it does |
//! |---|---|
//! | `beginScenario(cash)` | loads the scenario's own save, sets the expansion, runs `commonSetup(start, triggers)`, applies the `[start]` resets and the starting cash |
//! | `resumeScenario` | a not-running manager becomes running and runs `commonSetup(resume, ...)` |
//! | `prepareScenario` | builds the timer, the `[goals]` list and every `extragoals` file's goals |
//! | `commonSetup(section, key)` | economy and research setup, marketing, layouts, the scenario's triggers, ambients |
//! | `endScenario` | ends the scenario, picks the result string from the loaded path and offers the next scenario |
//! | `setCash(amount)`, `addCash(amount)` | adjust the zoo's cash |
//!
//! `getName`, `getExpansionLocked` and `getDefaultExpansionID` are `BFScenarioMgr` config readers ported here alongside
//! `commonSetup`, which calls them.

use std::ffi::{CStr, c_void};

use openzt_detour::{
    generated::{
        bfapp::GET_INSTALLED_EXPANSION,
        bfconfigfile::{ATTEMPT_0, CONSTRUCTOR_2 as DEFAULT_CONFIG_CONSTRUCTOR, GET_INT, GET_INT_LIST, GET_STRING, GET_STRING_LIST, RELEASE},
        bfresource::FIND_0,
        bfscenariomgr::{ADD_GOAL, CLEAR_GOALS, GET_DEFAULT_EXPANSION_ID, GET_EXPANSION_LOCKED, GET_NAME},
        bfuimgr::{CONFIRM_DIALOG_0, GET_ELEMENT_0, HIDE_BUSY_CURSOR, SHOW_BUSY_CURSOR},
        bfworldmgr::{INIT_UNLOCKED_ENTITIES, UNLOCK_ENTITY},
        standalone::{FCLOSE, FOPEN, OPERATOR_DELETE, OPERATOR_NEW},
        uicontrol::SET_ANIMATION,
        zoostatus::RESET_FINANCE_INFO,
        ztapp::GET_APP,
        ztcheat::START_OF_GAME,
        ztgamemgr::{ADD_CASH as GAME_MGR_ADD_CASH, OVERRIDE_NEW_GAME_DEFAULTS},
        ztmarketingmgr::{CLEAR_CONFIGURATIONS, LOAD_CONFIGURATIONS},
        ztresearchmgr::{CLEAR_BRANCHES, LOAD_BRANCHES},
        ztscenariogoal::CREATE as CREATE_GOAL,
        ztscenariotimer::CONSTRUCTOR as TIMER_CONSTRUCTOR,
        ztui_expansionselect::{DISABLE_EXPANSION_ID, ENABLE_EXPANSION_ID, SET_EXPANSION_ID},
        ztscenariomgr::COMMON_SETUP,
        ztui_gameopts::{LOAD_FILE, STOP_GAME},
        ztui_general::HIDE_ALL_LAYOUTS,
        ztworldmgr::{ADD_AMBIENT_EFFECT, GUESTICIDE, HEAL_ALL_FENCES, RESET_ANIMAL_COUNTS, RESET_GUESTS_WITHOUT_REMOVING, RESET_SCENERY},
    },
};

use super::display::{multi_trigger, restore_ui, set_icons};
use super::manager::{
    clear_tree, expansion_id, mgr_offsets, release_head, tree_next,
};
use crate::{
    globals::get_module_base,
    owned_strings::{alloc_buffer, free_buffer},
    pool_vec::PoolVec,
    util::{function_at, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_string::c_string_bytes,
};

/// `GLOBAL_BFUIMgr`, an object, as an RVA.
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
/// Pointer variables holding the live managers.
const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0063_8040 - 0x40_0000;
const GLOBAL_ZTGAMEMGR_RVA: u32 = 0x0063_8048 - 0x40_0000;
const GLOBAL_ZTHABITATMGR_RVA: u32 = 0x0063_805c - 0x40_0000;
const GLOBAL_ZTMARKETINGMGR_RVA: u32 = 0x0063_9000 - 0x40_0000;
const GLOBAL_ZTRESEARCHMGR_RVA: u32 = 0x0063_9010 - 0x40_0000;
/// The vector of expansion entries (`0x14` bytes each, the id first) that `ZTUI::expansionselect` keeps, an object, as an RVA.
const EXPANSION_LIST_RVA: u32 = 0x0063_9030 - 0x40_0000;
const EXPANSION_ENTRY_SIZE: u32 = 0x14;

/// Pointer variables holding the config section and key names this class reads.
mod names {
    pub const START: u32 = 0x0063_e3bc;
    pub const DESC: u32 = 0x0063_e3ac;
    pub const NAME: u32 = 0x0063_e3b0;
    pub const EXPANSION_LOCKED: u32 = 0x0064_20cc;
    pub const DEFAULT_EXPANSION: u32 = 0x0064_20e0;
    pub const SAVEGAME: u32 = 0x0063_f860;
    pub const RESET: u32 = 0x0064_1ad4;
    pub const RESET_DATE: u32 = 0x0064_e978;
    pub const RESET_ANIMALS: u32 = 0x0064_e964;
    pub const RESET_GUESTS: u32 = 0x0064_e954;
    pub const RESET_HABITATS: u32 = 0x0064_e988;
    pub const RESET_FENCES: u32 = 0x0064_1ae0;
    pub const SET_CASH: u32 = 0x0064_1af0;
    pub const ADD_CASH: u32 = 0x0064_1afc;
    pub const TRIGGERS: u32 = 0x0063_f850;
    pub const RESUME: u32 = 0x0063_f838;
    /// Read at call time: `resumeScenario` passes it as `commonSetup`'s key.
    pub const RESUME_KEY: u32 = 0x0063_f830;
    pub const ECONOMY_FILE: u32 = 0x0064_1bf4;
    pub const ECONOMY: u32 = 0x0064_20c0;
    pub const RESEARCH: u32 = 0x0064_1bf0;
    pub const MARKETING: u32 = 0x0064_1aa8;
    pub const LAYOUTS: u32 = 0x0064_1a90;
    pub const AMBIENTS: u32 = 0x0064_1abc;
    pub const ID: u32 = 0x0064_1acc;
    pub const GOALS: u32 = 0x0063_f698;
    pub const GOAL: u32 = 0x0063_f6a4;
    pub const EXTRA_GOALS: u32 = 0x0063_f760;
    pub const COMPLETION: u32 = 0x0064_61c8;
    pub const UNLOCK: u32 = 0x0064_61d8;
}

/// The `"rb"` mode string `beginScenario` opens the save with.
const READ_BINARY_MODE_RVA: u32 = 0x0063_e3f8 - 0x40_0000;
/// The `"."` the research and `extragoals` paths are split at, and the empty string used when there is nothing to split.
const PATH_SEPARATOR: u8 = b'.';
/// `commonSetup` keeps at most this many bytes of a research path's name part.
const RESEARCH_NAME_LIMIT: usize = 6;
/// The animation `endScenario` starts on the result panel.
const RESULT_ANIMATION_RVA: u32 = 0x0064_616c - 0x40_0000;
/// The two result panel elements' id words and the base the ids are added to.
const RESULT_ELEMENT_BASE: u32 = 0xb090;
const RESULT_TEXT_ID_RVA: u32 = 0x0063_b944 - 0x40_0000;
const RESULT_CONTROL_ID_RVA: u32 = 0x0063_885a - 0x40_0000;

/// The hard-coded campaign scenario paths `endScenario` recognises (vanilla pointer globals at `0x6460e8..=0x6461a8`).
pub(crate) mod scenario_paths {
    use std::ffi::CStr;

    pub const SCN01A: &CStr = c"scenario/scn01a/scn01a.scn";
    pub const SCN01: &CStr = c"scenario/scn01/scn01.scn";
    pub const SCN02: &CStr = c"scenario/scn02/scn02.scn";
    pub const SCN19: &CStr = c"scenario/scn19/scn19.scn";
    pub const SCN27: &CStr = c"scenario/scn27/scn27.scn";
    pub const SCN28: &CStr = c"scenario/scn28/scn28.scn";
    pub const SCN28B: &CStr = c"scenario/scn28b/scn28b.scn";
}

/// Freelist head of the size class the resource search tree's head node (`0x14` bytes) belongs to.
const TREE20_HEAD_FREELIST_RVA: u32 = 0x0063_8008 - 0x40_0000;

mod vanilla_address {
    /// `BFConfigFile`'s (a `tree32`) default constructor.
    pub const CONFIG_CONSTRUCTOR: u32 = 0x004b_3805;
    /// The config tree's teardown: erases the nodes and hands the head back (`FUN_004ab2f7`, `fastcall`).
    pub const CONFIG_TREE_DESTRUCTOR: u32 = 0x004a_b2f7;
    /// The recursive node free of the `BFResource::find` result tree.
    pub const RESOURCE_TREE_ERASE_SUBTREE: u32 = 0x004b_4212;
    /// `BFUIMgr::load(path)`.
    pub const UI_LOAD: u32 = 0x0051_1054;
}

/// `ZTScenarioMgr` vtable slots, as byte offsets.
mod slot {
    pub const LOAD_PATH: u32 = 0x04;
    pub const BEGIN: u32 = 0x0c;
}

/// `ZTGameMgr` fields and slots.
mod game_mgr {
    pub const CASH: u32 = 0x0c;
    pub const ZOO_STATUS: u32 = 0x10;
    /// `ZTGameMgr`'s vtable slot 1, called with `(0, 1)` at the start of `commonSetup`.
    pub const START_SETUP_SLOT: u32 = 0x04;
}

/// `ZTHabitatMgr`: the flag `reset habitats` sets.
const HABITAT_MGR_RESET_FLAG: u32 = 0x68;

/// `BFUIElement` vtable slots `endScenario` uses.
mod element_slot {
    pub const SHOW: u32 = 0x4c;
    pub const SET_RESULT_TEXT: u32 = 0xc8;
}

/// The ids of the end-of-scenario text panel and the confirmation dialog's answer.
const DIALOG_ANSWER_YES: u32 = 7;
const NEXT_SCENARIO_ELEMENT: u32 = 0x1a;
const FINAL_SCENARIO_ELEMENT: u32 = 0x20;

/// `extragoals` files' config size and alignment.
const CONFIG_SIZE: u32 = 0x0c;
const CONFIG_ALIGN: usize = 4;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn pointer_global(address: u32) -> u32 {
    get_from_memory::<u32>(module_address(address - 0x40_0000))
}

fn pointer_variable(rva: u32) -> u32 {
    get_from_memory::<u32>(module_address(rva))
}

fn ui_mgr() -> *const u32 {
    module_address(GLOBAL_BFUIMGR_RVA) as *const u32
}

unsafe fn show_busy_cursor() {
    unsafe { SHOW_BUSY_CURSOR.hooked()(ui_mgr()) };
}

unsafe fn hide_busy_cursor() {
    unsafe { HIDE_BUSY_CURSOR.hooked()(ui_mgr()) };
}

unsafe fn call_vanilla_cdecl(address: u32, args: &[u32]) {
    unsafe {
        match args {
            [] => function_at::<unsafe extern "cdecl" fn()>(address)(),
            [a] => function_at::<unsafe extern "cdecl" fn(u32)>(address)(*a),
            [a, b, c] => function_at::<unsafe extern "cdecl" fn(u32, u32, u32)>(address)(*a, *b, *c),
            _ => unreachable!("no vanilla cdecl call takes {} arguments here", args.len()),
        }
    }
}

/// `ZTScenarioMgr::setCash` (`0x5b0f17`, `stdcall(f32)`): moves the zoo's cash to `amount`.
pub(crate) unsafe fn set_cash(amount: f32) {
    let game_mgr = pointer_variable(GLOBAL_ZTGAMEMGR_RVA);
    let cash = get_from_memory::<f32>(game_mgr + game_mgr::CASH);
    unsafe { GAME_MGR_ADD_CASH.hooked()(game_mgr as *const u32, amount - cash) };
}

/// `ZTScenarioMgr::addCash` (`0x60ccc2`, `stdcall(f32)`): `ZTGameMgr::addCash(amount)`.
pub(crate) unsafe fn add_cash(amount: f32) {
    let game_mgr = pointer_variable(GLOBAL_ZTGAMEMGR_RVA);
    unsafe { GAME_MGR_ADD_CASH.hooked()(game_mgr as *const u32, amount) };
}

/// `ZTScenarioMgr::resumeScenario` (`0x58fb34`): a manager that is not running becomes running and runs `commonSetup` over the
/// `[resume]` triggers. Answers whether it did.
pub(crate) unsafe fn resume_scenario(this: u32) -> u32 {
    unsafe { show_busy_cursor() };
    let was_not_running = get_from_memory::<u32>(this + mgr_offsets::STATE) != 0;
    if was_not_running {
        save_to_memory(this + mgr_offsets::STATE, 0u32);
        unsafe { COMMON_SETUP.hooked()(this as *const u32, pointer_global(names::RESUME) as *const i8, pointer_global(names::RESUME_KEY) as *const i8) };
    }
    unsafe { hide_busy_cursor() };
    was_not_running as u32
}

/// `getInt` of a `[start]` key into `out`.
unsafe fn start_int(config: u32, key: u32, out: &mut i32) -> bool {
    unsafe { GET_INT.hooked()(config as *const u32, pointer_global(names::START), pointer_global(key), out as *mut i32 as *const u32) }
}

/// A `[start]` key that is present and above zero.
unsafe fn start_flag(config: u32, key: u32) -> bool {
    let mut value = 0i32;
    unsafe { start_int(config, key, &mut value) && value > 0 }
}

/// `ZTScenarioMgr::beginScenario` (`0x4c998b`): starts the manager by loading the scenario's own save, then applies `[start]`.
/// `cash` below zero reads `setcash` and `addcash` from the file instead of setting the cash to it. Answers 1 on success; any
/// failure leaves the manager running (its state is already 0 by then) and answers 0.
pub(crate) unsafe fn begin_scenario(this: u32, cash: i32) -> u32 {
    use mgr_offsets::*;
    unsafe { show_busy_cursor() };
    if get_from_memory::<u32>(this + STATE) == 0 {
        unsafe { hide_busy_cursor() };
        return 0;
    }
    save_to_memory(this + STATE, 0u32);
    let config = this + CONFIG;
    let mut savegame = 0u32;
    let found = unsafe {
        GET_STRING.hooked()(config as *const u32, pointer_global(names::START) as *const u32, pointer_global(names::SAVEGAME) as *const u32, &raw mut savegame as *const u32)
    };
    if !found || savegame == 0 {
        unsafe { hide_busy_cursor() };
        return 0;
    }
    let file = unsafe { FOPEN.hooked()(savegame, module_address(READ_BINARY_MODE_RVA) as *const i8) };
    if file.is_null() {
        unsafe { hide_busy_cursor() };
        return 0;
    }
    if !low_byte_bool(unsafe { LOAD_FILE.hooked()(file as *const u8) }) {
        unsafe {
            FCLOSE.hooked()(file);
            hide_busy_cursor();
        }
        return 0;
    }
    unsafe {
        show_busy_cursor();
        FCLOSE.hooked()(file);
        SET_EXPANSION_ID.hooked()(expansion_id(this) as i32);
        COMMON_SETUP.hooked()(this as *const u32, pointer_global(names::START) as *const i8, pointer_global(names::TRIGGERS) as *const i8);
    }
    let world = pointer_variable(GLOBAL_ZTWORLDMGR_RVA);
    unsafe { INIT_UNLOCKED_ENTITIES.hooked()(world as *const u32) };
    let habitat_mgr = pointer_variable(GLOBAL_ZTHABITATMGR_RVA);
    let game = pointer_variable(GLOBAL_ZTGAMEMGR_RVA);

    unsafe {
        let mut reset = 0i32;
        start_int(config, names::RESET, &mut reset);
        if reset > 0 || start_flag(config, names::RESET_DATE) {
            RESET_FINANCE_INFO.hooked()((game + game_mgr::ZOO_STATUS) as *const u32);
            RESET_SCENERY.hooked()(world as i32);
            RESET_GUESTS_WITHOUT_REMOVING.hooked()(world as i32);
        }
        if reset > 0 || start_flag(config, names::RESET_ANIMALS) {
            RESET_ANIMAL_COUNTS.hooked()();
        }
        if reset > 0 || start_flag(config, names::RESET_GUESTS) {
            GUESTICIDE.hooked()(world as *const u32, std::ptr::null::<i32>());
        }
        if reset > 0 || start_flag(config, names::RESET_HABITATS) {
            save_to_memory(habitat_mgr + HABITAT_MGR_RESET_FLAG, 1u32);
        }
        if start_flag(config, names::RESET_FENCES) {
            HEAL_ALL_FENCES.hooked()(world as *const u32);
        }
    }

    unsafe {
        if cash < 0 {
            let mut amount = 0i32;
            if start_int(config, names::SET_CASH, &mut amount) {
                set_cash(amount as f32);
            }
            if start_int(config, names::ADD_CASH, &mut amount) {
                add_cash(amount as f32);
            }
        } else {
            set_cash(cash as f32);
        }
        hide_busy_cursor();
    }
    1
}

/// A string's bytes read from a `{begin, end, cap}` string object.
fn string_object_bytes(address: u32) -> Vec<u8> {
    crate::vanilla_string::object_bytes(address)
}

/// What `endScenario` finds in the loaded path: the result string, the scenario that follows it and the panel it chooses.
#[derive(Debug, PartialEq, Eq)]
struct EndChoice {
    /// The result text id (before adding 1 on a loss).
    message_base: u32,
    /// A "yes" answer shows element `0x1a` for one of the campaign scenarios the table names, `0x20` for any other path.
    known_scenario: bool,
    /// The next scenario's path as a C string, or `None`.
    next_scenario: Option<&'static CStr>,
}

/// `endScenario`'s choice from the loaded scenario's `path` and the installed expansions (`has_expansion(n)` answers for 1 and 2).
fn choose_end(path: &[u8], has_expansion: impl Fn(u32) -> bool) -> EndChoice {
    use scenario_paths::*;
    let is = |candidate: &CStr| path == candidate.to_bytes();
    // Each arm: (message base, known_scenario, next scenario).
    let (message_base, known_scenario, next_scenario) = if is(SCN01A) {
        (0x3ee8, true, Some(SCN01))
    } else if is(SCN01) {
        (0x3ee8, true, Some(SCN02))
    } else if is(SCN02) {
        if has_expansion(1) {
            (0x3ee8, true, Some(SCN19))
        } else if has_expansion(2) {
            (0x3ee8, true, Some(SCN27))
        } else {
            (0x3ee6, true, None)
        }
    } else if is(SCN19) {
        if has_expansion(2) {
            (0x3ee8, true, Some(SCN27))
        } else {
            (0x3ee6, true, None)
        }
    } else if is(SCN27) {
        (0x3ee8, true, Some(SCN28))
    } else if is(SCN28) {
        (0x3ee8, true, Some(SCN28B))
    } else if is(SCN28B) {
        (0x3ee6, true, None)
    } else {
        (0x3ee4, false, None)
    };
    EndChoice { message_base, known_scenario, next_scenario }
}

unsafe fn has_installed_expansion(number: u32) -> bool {
    let app = unsafe { GET_APP.hooked()() };
    unsafe { GET_INSTALLED_EXPANSION.hooked()(app, number) }
}

unsafe fn expansion_entries() -> (u32, u32) {
    let list = module_address(EXPANSION_LIST_RVA);
    let begin = get_from_memory::<u32>(list);
    let end = get_from_memory::<u32>(list + 4);
    (begin, (end.wrapping_sub(begin) as i32 / EXPANSION_ENTRY_SIZE as i32) as u32)
}

unsafe fn enable_all_expansions() {
    let (_, count) = unsafe { expansion_entries() };
    for index in 0..count {
        let (begin, _) = unsafe { expansion_entries() };
        let id = get_from_memory::<u32>(begin + index * EXPANSION_ENTRY_SIZE);
        unsafe { ENABLE_EXPANSION_ID.hooked()(id as i32) };
    }
}

/// `ZTScenarioMgr::endScenario` (`0x48a408`): the base class ends the scenario; on a manager that was running, the layouts are
/// hidden, every expansion is enabled again, a won scenario unlocks its `[completion] unlock` entities and the result panel
/// is shown with a text chosen from the loaded path (`scn01a` to `scn28b` are the campaign's chain). A "yes" answer stops
/// the game and shows the main or the campaign-end panel; any other answer loads and begins the next scenario in the chain.
/// Answers 1 when the base class ended the scenario and the panel was shown (or declined), 0 otherwise.
pub(crate) unsafe fn end_scenario(this: u32) -> u32 {
    use mgr_offsets::*;
    use openzt_detour::generated::bfscenariomgr::END_SCENARIO as BASE_END_SCENARIO;
    if !unsafe { BASE_END_SCENARIO.hooked()(this as *const u32) } {
        return 0;
    }
    unsafe {
        HIDE_ALL_LAYOUTS.hooked()(0);
        enable_all_expansions();
    }
    if get_from_memory::<u32>(this + STATE) == 1 {
        let list = unsafe {
            let mut list = PoolVec::four_byte_elements();
            GET_INT_LIST.hooked()(
                (this + CONFIG) as *const u32,
                list.out_pointer() as *mut u32,
                pointer_global(names::COMPLETION) as *const i8,
                pointer_global(names::UNLOCK) as *const i8,
            );
            list
        };
        let world = pointer_variable(GLOBAL_ZTWORLDMGR_RVA);
        for index in 0..(list.end().wrapping_sub(list.begin()) >> 2) {
            unsafe { UNLOCK_ENTITY.hooked()(world as *const u32, get_from_memory::<i32>(list.begin() + index * 4)) };
        }
    }
    unsafe { restore_ui() };

    let path = string_object_bytes(this + PATH);
    let choice = choose_end(&path, |number| unsafe { has_installed_expansion(number) });
    let lost = get_from_memory::<u32>(this + STATE) != 1;
    let message = choice.message_base + lost as u32;

    let text_panel = unsafe { GET_ELEMENT_0.hooked()(ui_mgr(), (get_from_memory::<u16>(module_address(RESULT_TEXT_ID_RVA)) as u32 + RESULT_ELEMENT_BASE) as i32) } as u32;
    let control = unsafe { GET_ELEMENT_0.hooked()(ui_mgr(), (get_from_memory::<u16>(module_address(RESULT_CONTROL_ID_RVA)) as u32 + RESULT_ELEMENT_BASE) as i32) } as u32;
    if text_panel == 0 || control == 0 {
        return 0;
    }
    unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(text_panel, element_slot::SET_RESULT_TEXT)(text_panel, message, 0);
        SET_ANIMATION.hooked()(control as *const u32, module_address(RESULT_ANIMATION_RVA) as *const i8, true);
    }
    let answer = unsafe { CONFIRM_DIALOG_0.hooked()(ui_mgr(), RESULT_ELEMENT_BASE as i32, 4, 1, 0, 0) };
    if answer == DIALOG_ANSWER_YES {
        let element_id = if choice.known_scenario { NEXT_SCENARIO_ELEMENT } else { FINAL_SCENARIO_ELEMENT };
        let element = unsafe { GET_ELEMENT_0.hooked()(ui_mgr(), element_id as i32) } as u32;
        if element != 0 {
            unsafe {
                STOP_GAME.hooked()();
                virtual_method::<unsafe extern "thiscall" fn(u32)>(element, element_slot::SHOW)(element);
            }
        }
    } else if let Some(next) = choice.next_scenario {
        unsafe {
            show_busy_cursor();
            virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(this, slot::LOAD_PATH)(this, next.as_ptr() as u32);
            hide_busy_cursor();
            virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(this, slot::BEGIN)(this, -1);
        }
    }
    1
}

/// `BFScenarioMgr::getName` (`0x4fc83c`): `[desc] name`, 0 when the key is missing.
pub(crate) unsafe fn scenario_name(this: u32) -> i32 {
    let mut value = 0i32;
    unsafe {
        GET_INT.hooked()((this + mgr_offsets::CONFIG) as *const u32, pointer_global(names::DESC), pointer_global(names::NAME), &raw mut value as *const u32);
    }
    value
}

/// `BFScenarioMgr::getExpansionLocked` (`0x592257`): `[desc] expansionLocked` is present and non-zero.
pub(crate) unsafe fn expansion_locked(this: u32) -> bool {
    let mut value = 0i32;
    unsafe {
        GET_INT.hooked()((this + mgr_offsets::CONFIG) as *const u32, pointer_global(names::DESC), pointer_global(names::EXPANSION_LOCKED), &raw mut value as *const u32);
    }
    value != 0
}

/// `BFScenarioMgr::getDefaultExpansionID` (`0x457816`): `[desc] defaultExpansion`, which defaults to `getExpansionID`.
pub(crate) unsafe fn default_expansion_id(this: u32) -> i32 {
    let mut value = unsafe { expansion_id(this) } as i32;
    unsafe {
        GET_INT.hooked()((this + mgr_offsets::CONFIG) as *const u32, pointer_global(names::DESC), pointer_global(names::DEFAULT_EXPANSION), &raw mut value as *const u32);
    }
    value
}

/// Where a path is cut for `BFResource::find`: at its last `.`, unless that is missing or the last byte.
fn split_path(path: &[u8], name_limit: usize) -> (Vec<u8>, Vec<u8>) {
    let separator = path.iter().rposition(|byte| *byte == PATH_SEPARATOR);
    match separator {
        Some(position) if position + 1 < path.len() => {
            let name_length = position.min(name_limit).min(path.len());
            (path[..name_length].to_vec(), path[position..].to_vec())
        }
        _ => (path.to_vec(), Vec::new()),
    }
}

/// Every resource `BFResource::find` lists for a path cut by [`split_path`].
unsafe fn find_resources(first: &[u8], second: &[u8]) -> Vec<u32> {
    let mut first = first.to_vec();
    first.push(0);
    let mut second = second.to_vec();
    second.push(0);
    let mut tree = [0u32; 3];
    let tree_address = tree.as_mut_ptr() as u32;
    unsafe { FIND_0.hooked()(tree_address as *const c_void, first.as_ptr() as u32, second.as_ptr() as u32) };
    let head = get_from_memory::<u32>(tree_address);
    let mut found = Vec::new();
    let mut node = get_from_memory::<u32>(head + 8);
    while node != head && found.len() < 4096 {
        found.push(get_from_memory::<u32>(node + 0x10));
        node = tree_next(node);
    }
    unsafe {
        clear_tree(tree_address, 4, vanilla_address::RESOURCE_TREE_ERASE_SUBTREE);
    }
    release_head(tree_address, module_address(TREE20_HEAD_FREELIST_RVA));
    found
}

unsafe fn string_list(config: u32, section: u32, key: u32) -> PoolVec {
    let mut list = PoolVec::four_byte_elements();
    unsafe { GET_STRING_LIST.hooked()(config as *const u32, list.out_pointer() as *mut u32, section as *const i8, key as *const i8) };
    list
}

fn list_entries(list: &PoolVec) -> Vec<u32> {
    (0..list.end().wrapping_sub(list.begin()) >> 2).map(|index| get_from_memory::<u32>(list.begin() + index * 4)).collect()
}

/// `ZTScenarioMgr::commonSetup(section, key)` (`0x58ed1f`): the setup `beginScenario` and `resumeScenario` share. It restores the
/// UI, enables every expansion and then restricts them to the scenario's, loads the scenario's economy over the game defaults,
/// reloads the research branches and the marketing configurations, loads the layouts, runs the triggers of `[section] key`,
/// starts the cheats and adds the scenario's ambient effects.
pub(crate) unsafe fn common_setup(this: u32, section: u32, key: u32) {
    use mgr_offsets::*;
    let config = this + CONFIG;
    let mut temp = [0u32; 3];
    let temp_address = temp.as_mut_ptr() as u32;
    unsafe {
        function_at::<unsafe extern "thiscall" fn(u32)>(vanilla_address::CONFIG_CONSTRUCTOR)(temp_address);
        RELEASE.hooked()(temp_address as *const u32);
    }
    let world = pointer_variable(GLOBAL_ZTWORLDMGR_RVA);
    let game = pointer_variable(GLOBAL_ZTGAMEMGR_RVA);
    let research = pointer_variable(GLOBAL_ZTRESEARCHMGR_RVA);
    let marketing = pointer_variable(GLOBAL_ZTMARKETINGMGR_RVA);

    unsafe {
        restore_ui();
        virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(game, game_mgr::START_SETUP_SLOT)(game, 0, 1);
        enable_all_expansions();
    }

    let name = unsafe { GET_NAME.hooked()(this as *const u32) };
    let disable_from = |keep: Option<u32>| unsafe {
        let (_, count) = expansion_entries();
        for index in 2..count {
            let (begin, _) = expansion_entries();
            let id = get_from_memory::<u32>(begin + index * EXPANSION_ENTRY_SIZE);
            if keep != Some(id) {
                DISABLE_EXPANSION_ID.hooked()(id as i32);
            }
        }
    };
    if ((0x3e80..=0x3e8f).contains(&name)) || name == 0x3e96 {
        unsafe { SET_EXPANSION_ID.hooked()(1) };
        disable_from(None);
    } else if unsafe { GET_EXPANSION_LOCKED.hooked()(this as *const u32) } {
        unsafe {
            SET_EXPANSION_ID.hooked()(GET_DEFAULT_EXPANSION_ID.hooked()(this as *const u32));
            disable_from(Some(expansion_id(this)));
        }
    }

    unsafe {
        if ATTEMPT_0.hooked()(temp_address as *const u32, pointer_global(names::ECONOMY_FILE) as *const i8) {
            OVERRIDE_NEW_GAME_DEFAULTS.hooked()(game as *const u32, temp_address as *const u32);
        }
        let mut economy = 0u32;
        if GET_STRING.hooked()(config as *const u32, pointer_global(names::START) as *const u32, pointer_global(names::ECONOMY) as *const u32, &raw mut economy as *const u32)
            && ATTEMPT_0.hooked()(temp_address as *const u32, economy as *const i8)
        {
            OVERRIDE_NEW_GAME_DEFAULTS.hooked()(game as *const u32, temp_address as *const u32);
        }
        CLEAR_BRANCHES.hooked()(research as *const u32);
    }

    let research_files = unsafe { string_list(config, pointer_global(names::START), pointer_global(names::RESEARCH)) };
    for entry in list_entries(&research_files) {
        let (first, second) = split_path(&c_string_bytes(entry), RESEARCH_NAME_LIMIT);
        for resource in unsafe { find_resources(&first, &second) } {
            unsafe { LOAD_BRANCHES.hooked()(research as *const u32, resource as *const i8) };
        }
    }
    drop(research_files);

    unsafe {
        let mut marketing_file = 0u32;
        if GET_STRING.hooked()(config as *const u32, pointer_global(names::START) as *const u32, pointer_global(names::MARKETING) as *const u32, &raw mut marketing_file as *const u32) {
            LOAD_CONFIGURATIONS.hooked()(marketing as *const u32, marketing_file as *const i8);
        } else {
            CLEAR_CONFIGURATIONS.hooked()(marketing as *const u32);
        }
        let mut layouts = 0u32;
        if GET_STRING.hooked()(config as *const u32, pointer_global(names::START) as *const u32, pointer_global(names::LAYOUTS) as *const u32, &raw mut layouts as *const u32) {
            function_at::<unsafe extern "thiscall" fn(u32, u32) -> u32>(vanilla_address::UI_LOAD)(ui_mgr() as u32, layouts);
        }
        multi_trigger(config, section, key);
        START_OF_GAME.hooked()();
    }

    let mut ambients = PoolVec::four_byte_elements();
    unsafe {
        GET_INT_LIST.hooked()(config as *const u32, ambients.out_pointer() as *mut u32, pointer_global(names::AMBIENTS) as *const i8, pointer_global(names::ID) as *const i8);
    }
    for id in list_entries(&ambients) {
        unsafe { ADD_AMBIENT_EFFECT.hooked()(world as *const u32, id as i32) };
    }
    drop(ambients);

    unsafe {
        RELEASE.hooked()(temp_address as *const u32);
        function_at::<unsafe extern "fastcall" fn(u32)>(vanilla_address::CONFIG_TREE_DESTRUCTOR)(temp_address);
    }
}

/// `ZTScenarioMgr::prepareScenario` (`0x58de8a`): a manager that is not running becomes "none" (4) and its goals are rebuilt:
/// the duration timer, the `[goals]` section's goals, and the goals of every file the `extragoals` list names (found through
/// `BFResource::find`, each kept as a config in the vector at `+0x40`). Answers 1, or 0 when the manager was running.
pub(crate) unsafe fn prepare_scenario(this: u32) -> u32 {
    use mgr_offsets::*;
    if get_from_memory::<u32>(this + STATE) == 0 {
        return 0;
    }
    save_to_memory(this + STATE, 4u32);
    unsafe {
        show_busy_cursor();
        CLEAR_GOALS.hooked()(this as *const u32);
    }
    let config = this + CONFIG;
    unsafe {
        let timer = OPERATOR_NEW.hooked()(0x28) as u32;
        let timer = if timer == 0 { 0 } else { TIMER_CONSTRUCTOR.hooked()(timer as *const u32, config as *const c_void) as u32 };
        ADD_GOAL.hooked()(this as *const u32, timer as *const c_void);
    }
    let goals = unsafe { string_list(config, pointer_global(names::GOALS), pointer_global(names::GOAL)) };
    for name in list_entries(&goals) {
        unsafe {
            let goal = CREATE_GOAL.hooked()(config as *const u32, name);
            ADD_GOAL.hooked()(this as *const u32, goal as *const c_void);
        }
    }
    drop(goals);

    unsafe { free_extra_configs(this) };
    let extra = unsafe { string_list(config, pointer_global(names::START), pointer_global(names::EXTRA_GOALS)) };
    let mut path_entries = Vec::new();
    for entry in list_entries(&extra) {
        let (first, second) = split_path(&c_string_bytes(entry), usize::MAX);
        path_entries.extend(unsafe { find_resources(&first, &second) });
    }

    if !path_entries.is_empty() {
        let bytes = path_entries.len() * CONFIG_SIZE as usize;
        let buffer = alloc_buffer(bytes, CONFIG_ALIGN) as u32;
        let end = buffer + bytes as u32;
        save_to_memory(this + EXTRA_CONFIGS, buffer);
        save_to_memory(this + EXTRA_CONFIGS + 4, end);
        save_to_memory(this + EXTRA_CONFIGS + 8, end);
        for index in 0..path_entries.len() {
            let slot = buffer + index as u32 * CONFIG_SIZE;
            unsafe { DEFAULT_CONFIG_CONSTRUCTOR.hooked()(slot as *const u32) };
        }
        for (index, path) in path_entries.iter().enumerate() {
            let extra_config = buffer + index as u32 * CONFIG_SIZE;
            if unsafe { ATTEMPT_0.hooked()(extra_config as *const u32, *path as *const i8) } {
                let goals = unsafe { string_list(extra_config, pointer_global(names::GOALS), pointer_global(names::GOAL)) };
                for name in list_entries(&goals) {
                    unsafe {
                        let goal = CREATE_GOAL.hooked()(extra_config as *const u32, name);
                        ADD_GOAL.hooked()(this as *const u32, goal as *const c_void);
                    }
                }
            }
        }
    }
    unsafe {
        set_icons(config);
        hide_busy_cursor();
    }
    drop(extra);
    1
}

/// Field offset of the `vector<BFConfigFile>` of the `extragoals` files.
const EXTRA_CONFIGS: u32 = 0x40;

/// Destroys every `BFConfigFile` in the manager's `extragoals` vector at `+0x40`, frees the backing buffer through
/// whichever allocator owns it (Rust or vanilla), and zeroes the three `{begin, end, cap}` words.
///
/// Callers must clear goals before calling this, because goals created from an extra file keep a pointer into it.
pub(crate) unsafe fn free_extra_configs(this: u32) {
    let begin = get_from_memory::<u32>(this + EXTRA_CONFIGS);
    let end = get_from_memory::<u32>(this + EXTRA_CONFIGS + 4);
    let capacity = get_from_memory::<u32>(this + EXTRA_CONFIGS + 8);
    let mut element = begin;
    while element < end {
        unsafe {
            RELEASE.hooked()(element as *const u32);
            function_at::<unsafe extern "fastcall" fn(u32)>(vanilla_address::CONFIG_TREE_DESTRUCTOR)(element);
        }
        element += CONFIG_SIZE;
    }
    if begin != 0 {
        let capacity_bytes = ((capacity.wrapping_sub(begin) / CONFIG_SIZE) * CONFIG_SIZE) as usize;
        if capacity_bytes > 0 {
            unsafe { free_buffer(begin as *mut u8, capacity_bytes, CONFIG_ALIGN) };
        }
    }
    save_to_memory(this + EXTRA_CONFIGS, 0u32);
    save_to_memory(this + EXTRA_CONFIGS + 4, 0u32);
    save_to_memory(this + EXTRA_CONFIGS + 8, 0u32);
}

/// `ZTScenarioMgr::~ZTScenarioMgr` (`0x504b62`): clears goals before releasing every extra config and the vector, runs
/// `BFScenarioMgr`'s destructor and deletes the manager when bit 0 of `flags` is set.
pub(crate) unsafe fn destruct(this: u32, flags: u8) -> u32 {
    use openzt_detour::generated::bfscenariomgr::DESTRUCTOR_0 as BASE_DESTRUCTOR;
    unsafe {
        CLEAR_GOALS.hooked()(this as *const u32);
        free_extra_configs(this);
        BASE_DESTRUCTOR.hooked()(this as *const u32);
    }
    if flags & 1 != 0 {
        unsafe { free_manager(this) };
    }
    this
}

/// `ZTScenarioMgr`'s vtable, stored by `ZTScenarioMgr::ZTScenarioMgr` (`0x524578`) after `BFScenarioMgr`'s constructor.
const ZTSCENARIOMGR_VTABLE: u32 = 0x0063_0d7c;

/// The allocation `CreateZTScenarioMgr` (`0x525e27`) asks `operator_new` for.
const MANAGER_BYTES: usize = 0x4c;

/// Every manager the Rust `create` detour built; [`free_manager`] frees only these through `Box`.
pub(crate) static SCENARIO_MGR_ALLOCATIONS: crate::alloc_registry::AllocRegistry = crate::alloc_registry::AllocRegistry::new("ZTScenarioMgr");

/// The last step of both scalar deleting destructors: a manager the create detour built goes back through `Box`, anything else
/// (a manager vanilla built before the detours were installed, or a test's vanilla pole) through vanilla's `operator delete`.
pub(crate) unsafe fn free_manager(this: u32) {
    if SCENARIO_MGR_ALLOCATIONS.release(this as *const u32) {
        drop(unsafe { Box::from_raw(this as *mut [u32; MANAGER_BYTES / 4]) });
    } else {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
}

/// `CreateZTScenarioMgr` (`0x525e27`) on `Box`: a zeroed `0x4c`-byte block, then vanilla's own `BFScenarioMgr` constructor
/// (`0x52428d`, which scans the scenario `.cfg` files and builds vanilla-allocated trees and strings that the ported
/// destructor already frees through vanilla's helpers), then what `ZTScenarioMgr`'s constructor adds: the empty extra-config
/// vector at `+0x40` and the vtable.
unsafe fn create_manager() -> u32 {
    use openzt_detour::generated::bfscenariomgr::CONSTRUCTOR as BASE_CONSTRUCTOR;
    let this = Box::into_raw(Box::new([0u32; MANAGER_BYTES / 4])) as u32;
    unsafe { BASE_CONSTRUCTOR.original()(this as *const u32) };
    save_to_memory(this + EXTRA_CONFIGS, 0u32);
    save_to_memory(this + EXTRA_CONFIGS + 4, 0u32);
    save_to_memory(this + EXTRA_CONFIGS + 8, 0u32);
    save_to_memory(this, ZTSCENARIOMGR_VTABLE);
    SCENARIO_MGR_ALLOCATIONS.register(this as *const u32);
    this
}

mod ztscenariomgr_detours {
    use openzt_detour::generated::{
        standalone::CREATE_ZTSCENARIO_MGR,
        ztscenariomgr::{ADD_CASH, BEGIN_SCENARIO, DESTRUCTOR, END_SCENARIO, PREPARE_SCENARIO, RESUME_SCENARIO, SET_CASH},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(SET_CASH)]
        unsafe extern "stdcall" fn set_cash_detour(amount: f32) {
            unsafe { set_cash(amount) }
        }

        #[detour(ADD_CASH)]
        unsafe extern "stdcall" fn add_cash_detour(amount: f32) {
            unsafe { add_cash(amount) }
        }

        #[detour(BEGIN_SCENARIO)]
        unsafe extern "thiscall" fn begin_scenario_detour(this: *const u32, cash: i32) -> u32 {
            unsafe { begin_scenario(this as u32, cash) }
        }

        #[detour(RESUME_SCENARIO)]
        unsafe extern "thiscall" fn resume_scenario_detour(this: *const u32) -> u32 {
            unsafe { resume_scenario(this as u32) }
        }

        #[detour(END_SCENARIO)]
        unsafe extern "thiscall" fn end_scenario_detour(this: *const u32) -> u32 {
            unsafe { end_scenario(this as u32) }
        }

        #[detour(PREPARE_SCENARIO)]
        unsafe extern "thiscall" fn prepare_scenario_detour(this: *const u32) -> bool {
            low_byte_bool(unsafe { prepare_scenario(this as u32) })
        }

        #[detour(COMMON_SETUP)]
        unsafe extern "thiscall" fn common_setup_detour(this: *const u32, section: *const i8, key: *const i8) {
            unsafe { common_setup(this as u32, section as u32, key as u32) }
        }

        #[detour(GET_NAME)]
        unsafe extern "thiscall" fn get_name_detour(this: *const u32) -> i32 {
            unsafe { scenario_name(this as u32) }
        }

        #[detour(GET_EXPANSION_LOCKED)]
        unsafe extern "thiscall" fn get_expansion_locked_detour(this: *const u32) -> bool {
            unsafe { expansion_locked(this as u32) }
        }

        #[detour(GET_DEFAULT_EXPANSION_ID)]
        unsafe extern "thiscall" fn get_default_expansion_id_detour(this: *const u32) -> i32 {
            unsafe { default_expansion_id(this as u32) }
        }

        #[detour(CREATE_ZTSCENARIO_MGR)]
        unsafe extern "stdcall" fn create_manager_detour() -> *const u32 {
            unsafe { create_manager() as *const u32 }
        }

        #[detour(DESTRUCTOR)]
        unsafe extern "thiscall" fn destructor_detour(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destruct(this as u32, flags) as *const u32 }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztscenariomgr detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    ztscenariomgr_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::ztscenariomgr_detours::detour_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choose(path: &[u8], expansions: &[u32]) -> EndChoice {
        choose_end(path, |number| expansions.contains(&number))
    }

    #[test]
    fn chain_scenarios_offer_the_next_one() {
        assert_eq!(choose(b"scenario/scn01a/scn01a.scn", &[]), EndChoice { message_base: 0x3ee8, known_scenario: true, next_scenario: Some(scenario_paths::SCN01) });
        assert_eq!(choose(b"scenario/scn01/scn01.scn", &[]).next_scenario, Some(scenario_paths::SCN02));
        assert_eq!(choose(b"scenario/scn27/scn27.scn", &[]).next_scenario, Some(scenario_paths::SCN28));
        assert_eq!(choose(b"scenario/scn28/scn28.scn", &[]).next_scenario, Some(scenario_paths::SCN28B));
    }

    #[test]
    fn expansion_gates_the_branch_after_scn02_and_scn19() {
        assert_eq!(choose(b"scenario/scn02/scn02.scn", &[1, 2]).next_scenario, Some(scenario_paths::SCN19));
        assert_eq!(choose(b"scenario/scn02/scn02.scn", &[2]).next_scenario, Some(scenario_paths::SCN27));
        assert_eq!(choose(b"scenario/scn02/scn02.scn", &[]), EndChoice { message_base: 0x3ee6, known_scenario: true, next_scenario: None });
        assert_eq!(choose(b"scenario/scn19/scn19.scn", &[2]).next_scenario, Some(scenario_paths::SCN27));
        assert_eq!(choose(b"scenario/scn19/scn19.scn", &[1]), EndChoice { message_base: 0x3ee6, known_scenario: true, next_scenario: None });
    }

    #[test]
    fn the_last_scenario_and_unknown_ones_have_no_next() {
        assert_eq!(choose(b"scenario/scn28b/scn28b.scn", &[1, 2]), EndChoice { message_base: 0x3ee6, known_scenario: true, next_scenario: None });
        assert_eq!(choose(b"scenario/scn36/scn36.scn", &[1, 2]), EndChoice { message_base: 0x3ee4, known_scenario: false, next_scenario: None });
        assert_eq!(choose(b"", &[1, 2]).message_base, 0x3ee4);
    }

    #[test]
    fn paths_split_at_the_last_dot() {
        assert_eq!(split_path(b"freeform/donation.scn", usize::MAX), (b"freeform/donation".to_vec(), b".scn".to_vec()));
        assert_eq!(split_path(b"research.cfg", RESEARCH_NAME_LIMIT), (b"resear".to_vec(), b".cfg".to_vec()));
        assert_eq!(split_path(b"ab.cfg", RESEARCH_NAME_LIMIT), (b"ab".to_vec(), b".cfg".to_vec()));
    }

    #[test]
    fn paths_without_a_usable_dot_are_kept_whole() {
        assert_eq!(split_path(b"nodot", usize::MAX), (b"nodot".to_vec(), Vec::new()));
        assert_eq!(split_path(b"trailing.", usize::MAX), (b"trailing.".to_vec(), Vec::new()));
        assert_eq!(split_path(b"", usize::MAX), (Vec::new(), Vec::new()));
    }
}
