#![allow(unused_imports)]

pub mod ztresearchmgr;
pub use ztresearchmgr::*;

pub(crate) mod save;
pub(crate) use save as research_save_reimplementation;

use openzt_detour_macro::detour_mod;
use tracing::{error, info, warn};

use super::models::{ZTResearchBranch, ZTResearchCategory, ZTResearchProgram};
use crate::{
    globals::{get_module_base, globals},
    lua_fn,
    util::get_from_memory,
};

const MAX_REASONABLE_BRANCHES: usize = 32;
const MAX_REASONABLE_CATEGORIES: usize = 128;
const MAX_REASONABLE_PROGRAMS: usize = 512;

/// Detours `ZTResearchMgr::forceResearch` onto `ZTResearchMgr::force_research`.
pub(crate) mod research_force_research_reimplementation {
    use openzt_detour_macro::detour_mod;

    use super::ztresearchmgr::ZTResearchMgr;

    #[detour_mod]
    mod detours {
        use openzt_detour::generated::ztresearchmgr::FORCE_RESEARCH;

        use super::ZTResearchMgr;
        use crate::util::ref_from_memory;

        #[detour(FORCE_RESEARCH)]
        unsafe extern "thiscall" fn force_research(this: *const u32, continue_program: bool) {
            let mgr = unsafe { ref_from_memory::<ZTResearchMgr>(this) };
            mgr.force_research(continue_program);
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise research-force-research-reimplementation detours: {e:?}");
        }
    }
}

/// Detours the standalone `forceResearch` cheat onto [`force_research_cheat`].
pub(crate) mod research_cheat_reimplementation {
    use openzt_detour_macro::detour_mod;

    #[detour_mod]
    mod detours {
        use openzt_detour::generated::standalone::FORCE_RESEARCH;

        #[detour(FORCE_RESEARCH)]
        unsafe extern "stdcall" fn force_research() {
            super::super::force_research_cheat();
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise research-cheat-reimplementation detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

/// Detours `ZTResearchProgram::onCompletion`/`reset` onto `ZTResearchProgram::on_completion`/`reset`.
pub(crate) mod research_program_completion_reimplementation {
    use openzt_detour_macro::detour_mod;

    use super::ZTResearchProgram;

    #[detour_mod]
    mod detours {
        use openzt_detour::generated::ztresearchprogram::{ON_COMPLETION, RESET};

        use super::ZTResearchProgram;
        use crate::util::ref_from_memory;

        #[detour(ON_COMPLETION)]
        unsafe extern "thiscall" fn on_completion(this: *const u32) -> bool {
            let program = unsafe { ref_from_memory::<ZTResearchProgram>(this) };
            program.on_completion() != 0
        }

        #[detour(RESET)]
        unsafe extern "thiscall" fn reset(this: *const u32) -> bool {
            let program = unsafe { ref_from_memory::<ZTResearchProgram>(this) };
            program.reset() != 0
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise research-program-completion-reimplementation detours: {e:?}");
        }
    }
}

/// Detours `ZTResearchMgr::update` onto `ZTResearchMgr::update`/`ZTResearchBranch::update`.
pub(crate) mod research_update_reimplementation {
    use openzt_detour_macro::detour_mod;

    use super::ztresearchmgr::ZTResearchMgr;

    #[detour_mod]
    mod detours {
        use openzt_detour::generated::ztresearchmgr::UPDATE;

        use super::ZTResearchMgr;
        use crate::util::ref_from_memory;

        #[detour(UPDATE)]
        unsafe extern "thiscall" fn update(this: *const u32, delta_ticks: u32) -> i32 {
            let mgr = unsafe { ref_from_memory::<ZTResearchMgr>(this) };
            mgr.update(delta_ticks);
            0
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise research-update-reimplementation detours: {e:?}");
        }
    }
}

/// a command that prints the top-level ZTResearchMgr summary
/// usage: `get_ztresearchmgr`
fn command_get_ztresearchmgr(_args: Vec<&str>) -> mlua::Result<String> {
    Ok(format!("{}", globals().ztresearchmgr()))
}

/// a command that resolves the ZTResearchMgr global step by step, logging each hop
/// usage: `debug_research_ptr`
fn command_debug_research_ptr(_args: Vec<&str>) -> mlua::Result<String> {
    let base = get_module_base("zoo.exe");
    info!("[research-debug] module base (\"zoo.exe\") = {:#x}", base);

    let global_slot = base as u32 + 0x0023_9010;
    info!("[research-debug] global slot address (base + 0x239010) = {:#x}", global_slot);

    let raw_slot_value = get_from_memory::<u32>(global_slot);
    info!("[research-debug] value stored at global slot = {:#x}", raw_slot_value);

    if raw_slot_value == 0 {
        error!("[research-debug] global slot is null; ZTResearchMgr not constructed yet, or the address/indirection is wrong");
        return Err(mlua::Error::runtime("global slot at base + 0x239010 is null"));
    }

    let mgr_ptr = globals().ztresearchmgr_ptr();
    info!("[research-debug] globals().ztresearchmgr_ptr() = {:#x}", mgr_ptr as u32);

    if mgr_ptr.is_null() {
        error!("[research-debug] resolved ZTResearchMgr pointer is null");
        return Err(mlua::Error::runtime("resolved ZTResearchMgr pointer is null"));
    }

    Ok(format!(
        "module_base={:#x} global_slot={:#x} raw_slot_value={:#x} mgr_ptr={:#x}",
        base, global_slot, raw_slot_value, mgr_ptr as u32
    ))
}

/// a command that prints every branch/category/program in the research tree
/// usage: `list_research`
fn command_list_research(_args: Vec<&str>) -> mlua::Result<String> {
    let mgr_ptr = globals().ztresearchmgr_ptr();
    info!("[research-debug] ztresearchmgr_ptr() = {:#x}", mgr_ptr as u32);
    if mgr_ptr.is_null() {
        error!("[research-debug] ZTResearchMgr pointer is null; run debug_research_ptr() for details");
        return Err(mlua::Error::runtime("ZTResearchMgr pointer is null"));
    }

    let mgr = globals().ztresearchmgr();
    info!("[research-debug] mgr.elapsed_ticks = {}", mgr.elapsed_ticks);

    let branch_count = mgr.branch_array.len();
    info!("[research-debug] mgr.branch_array.len() = {}", branch_count);
    if branch_count > MAX_REASONABLE_BRANCHES {
        error!(
            "[research-debug] branch_array.len() = {} exceeds MAX_REASONABLE_BRANCHES ({}); bailing out before dereferencing to avoid a crash - the global address/indirection is probably wrong",
            branch_count, MAX_REASONABLE_BRANCHES
        );
        return Err(mlua::Error::runtime(format!("implausible branch count {}", branch_count)));
    }

    let mut result = format!("{}\n", mgr);

    for i in 0..branch_count {
        let branch_ptr = mgr.branch_array.get_ptr(i);
        info!("[research-debug] branch[{}] ptr = {:#x}", i, branch_ptr);
        if branch_ptr == 0 {
            warn!("[research-debug] branch[{}] is null, skipping", i);
            continue;
        }
        let branch = mgr.branch(i);
        result.push_str(&format!("{}\n", branch));

        for (level_index, level) in branch.funding_levels().iter().enumerate() {
            result.push_str(&format!(
                "  FundingLevel[{}]: name={:?} rate(work)={} cost={}\n",
                level_index,
                level.name(),
                level.rate(),
                level.cost()
            ));
        }

        let category_count = branch.category_array.len();
        info!("[research-debug] branch[{}] (id={}) category_array.len() = {}", i, branch.id, category_count);
        if category_count > MAX_REASONABLE_CATEGORIES {
            error!(
                "[research-debug] branch[{}].category_array.len() = {} exceeds MAX_REASONABLE_CATEGORIES ({}); skipping this branch's categories",
                i, category_count, MAX_REASONABLE_CATEGORIES
            );
            continue;
        }

        for j in 0..category_count {
            let category_ptr = branch.category_array.get_ptr(j);
            info!("[research-debug] branch[{}].category[{}] ptr = {:#x}", i, j, category_ptr);
            if category_ptr == 0 {
                warn!("[research-debug] branch[{}].category[{}] is null, skipping", i, j);
                continue;
            }
            let category = branch.category(j);
            result.push_str(&format!("{}\n", category));

            let program_count = category.program_array.len();
            info!(
                "[research-debug] branch[{}].category[{}] (id={}) program_array.len() = {}",
                i, j, category.id, program_count
            );
            if program_count > MAX_REASONABLE_PROGRAMS {
                error!(
                    "[research-debug] branch[{}].category[{}].program_array.len() = {} exceeds MAX_REASONABLE_PROGRAMS ({}); skipping this category's programs",
                    i, j, program_count, MAX_REASONABLE_PROGRAMS
                );
                continue;
            }

            for k in 0..program_count {
                let program_ptr = category.program_array.get_ptr(k);
                info!("[research-debug] branch[{}].category[{}].program[{}] ptr = {:#x}", i, j, k, program_ptr);
                if program_ptr == 0 {
                    warn!("[research-debug] branch[{}].category[{}].program[{}] is null, skipping", i, j, k);
                    continue;
                }
                let program = category.program(k);
                result.push_str(&format!("{}\n", program));
            }
        }
    }

    Ok(result)
}

/// a command that prints each branch's currently selected category/program and funding level
/// usage: `current_research`
fn command_current_research(_args: Vec<&str>) -> mlua::Result<String> {
    let mgr = globals().ztresearchmgr();
    let mut result = String::new();

    for branch in mgr.branches() {
        result.push_str(&format!(
            "Branch {} ({:?}) - funding level {}",
            branch.id(),
            branch.name(),
            branch.current_funding_level()
        ));
        match branch.current_funding_rate() {
            Some(rate) => result.push_str(&format!(" (rate {}):\n", rate)),
            None => result.push_str(" (rate unavailable):\n"),
        }

        match branch.current_category() {
            Some(category) => {
                result.push_str(&format!("  category: id={} name={:?}\n", category.id(), category.name()))
            }
            None => result.push_str("  category: none selected\n"),
        }

        match branch.current_program() {
            Some(program) => {
                result.push_str(&format!(
                    "  program: id={}, progress={:.1}/{:.1}",
                    program.id(),
                    program.current_progress(),
                    program.target_cost()
                ));
                match branch.pct_remaining_on_program() {
                    Some(pct) => result.push_str(&format!(", {}% remaining", pct)),
                    None => result.push_str(", % remaining unavailable"),
                }
                match branch.days_remaining_on_program() {
                    Some(days) => result.push_str(&format!(", {:.1} days remaining\n", days)),
                    None => result.push_str(", days remaining unavailable\n"),
                }
            }
            None => result.push_str("  program: none selected\n"),
        }
    }

    Ok(result)
}

/// a command that would restore research progress from the active save file via `ZTResearchMgr::load`.
/// usage: `load_research`
fn command_load_research(_args: Vec<&str>) -> mlua::Result<String> {
    Err(mlua::Error::runtime(
        "load_research is currently unsupported: ZTResearchMgr::load needs a real save-file stream pointer and version, which aren't available from the console",
    ))
}

/// a command that triggers the same "force research" cheat the in-game button does
/// usage: `force_research`
fn command_force_research(_args: Vec<&str>) -> mlua::Result<String> {
    force_research_cheat();
    Ok("Forced research completion".to_string())
}

pub fn register_lua_commands() {
    lua_fn!("get_ztresearchmgr", "Returns ZTResearchMgr debug info", "get_ztresearchmgr()", || {
        command_get_ztresearchmgr(vec![])
    });

    lua_fn!(
        "debug_research_ptr",
        "Resolves the ZTResearchMgr global step by step, logging each hop",
        "debug_research_ptr()",
        || {
            command_debug_research_ptr(vec![])
        }
    );

    lua_fn!(
        "list_research",
        "Lists every research branch/category/program, logging every pointer as it's walked",
        "list_research()",
        || {
            command_list_research(vec![])
        }
    );

    lua_fn!(
        "current_research",
        "Shows each branch's currently selected category/program and funding level",
        "current_research()",
        || {
            command_current_research(vec![])
        }
    );

    lua_fn!(
        "load_research",
        "Restores research progress from the active save file",
        "load_research()",
        || {
            command_load_research(vec![])
        }
    );

    lua_fn!(
        "force_research",
        "Triggers the same 'force research' cheat the in-game button does",
        "force_research()",
        || {
            command_force_research(vec![])
        }
    );
}

/// Detours `ZTResearchBranch::pickRandomProgram` and `ZTResearchMgr::getProgram` for their vanilla callers.
pub(crate) mod research_branch_detours {
    use openzt_detour::generated::{ztresearchbranch::PICK_RANDOM_PROGRAM, ztresearchmgr::GET_PROGRAM};
    use openzt_detour_macro::detour_mod;

    use super::*;
    use crate::util::ref_from_memory;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(PICK_RANDOM_PROGRAM)]
        unsafe extern "thiscall" fn pick_random_program(this: *const u32) {
            unsafe { ref_from_memory::<ZTResearchBranch>(this) }.pick_random_program();
        }

        #[detour(GET_PROGRAM)]
        unsafe extern "thiscall" fn get_program(this: *const u32, id: i32) -> *const i16 {
            unsafe { ref_from_memory::<ZTResearchMgr>(this) }
                .get_program(id)
                .map_or(std::ptr::null(), |p| p as *const ZTResearchProgram as *const i16)
        }
    }

    pub(crate) fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztresearchbranch detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

/// Moves `ZTResearchMgr`'s allocation off vanilla's `operator_new`/`operator_delete` onto `Box`: `CreateZTResearchMgr`
/// (`0x51e293`) builds the manager with [`ZTResearchMgr::construct`], and the destructor body (`0x504d55`) and its scalar
/// deleting wrapper (`0x504d37`, vtable slot 0) tear it down. The native config loader owns the branch tree and the
/// branch array buffer, so the Rust teardown frees the buffer that vanilla's destructor would have pushed on its freelist.
///
/// Every `Box` free is gated on [`RESEARCH_MGR_ALLOCATIONS`]; an unregistered pointer is torn down as vanilla's own
/// layout (`destruction::destruct_vanilla_layout`). Absent under `vanilla-research-config`, where vanilla still builds the branch array.
#[cfg(not(feature = "vanilla-research-config"))]
mod research_allocator_detours {
    use openzt_detour::generated::{
        standalone::{CREATE_ZTRESEARCH_MGR, OPERATOR_DELETE},
        ztresearchmgr::{DESTRUCTOR_0, DESTRUCTOR_1},
    };
    use openzt_detour_macro::detour_mod;

    use super::*;
    use crate::{
        vanilla_string::VanillaString,
        ztresearch::{research_config_reimplementation::destruction, ztresearchmgr::RESEARCH_MGR_ALLOCATIONS},
    };

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CREATE_ZTRESEARCH_MGR)]
        unsafe extern "stdcall" fn create_zt_research_mgr() -> *const u32 {
            let section = VanillaString::new("UI");
            let key = VanillaString::new("filterChangesProgram");
            let filter_changes_program = crate::bfinifile::read(section.as_ptr() as u32, key.as_ptr() as u32, 0) != 0;
            let this = ZTResearchMgr::construct(filter_changes_program) as *const u32;
            RESEARCH_MGR_ALLOCATIONS.register(this);
            this
        }

        /// The scalar deleting wrapper (`0x504d37`); the generator labels it `DESTRUCTOR_0`.
        #[detour(DESTRUCTOR_0)]
        unsafe extern "thiscall" fn scalar_deleting_destructor(this: *const u32, delete_flag: u8) -> *const u32 {
            if !RESEARCH_MGR_ALLOCATIONS.owns(this) {
                unsafe { destruction::destruct_vanilla_layout(this) };
                if delete_flag & 1 != 0 {
                    unsafe { OPERATOR_DELETE.original()(this as u32) };
                }
                return this;
            }
            unsafe { destruction::destroy_mgr(this) };
            if delete_flag & 1 != 0 && RESEARCH_MGR_ALLOCATIONS.release(this) {
                drop(unsafe { Box::from_raw(this as *mut ZTResearchMgrAllocation) });
            }
            this
        }

        /// The destructor body (`0x504d55`); the generator labels it `DESTRUCTOR_1`.
        #[detour(DESTRUCTOR_1)]
        unsafe extern "thiscall" fn destructor_body(this: *const u32) -> *const u32 {
            if !RESEARCH_MGR_ALLOCATIONS.owns(this) {
                unsafe { destruction::destruct_vanilla_layout(this) };
                return this;
            }
            unsafe { destruction::destroy_mgr(this) };
            this
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztresearchmgr allocator detours: {e:?}");
        }
    }
}

/// `changeFunding` (`0x0046c2b9`): research panel callback for increasing (`!= 0xfa3`) or decreasing (`0xfa3`)
/// the currently selected research branch's funding level, then refreshing the panel via `updateInfo` (`0x004eae69`).
pub fn change_research_funding(element_id: i32) {
    let branch_ptr = unsafe { openzt_detour::generated::standalone::GET_BRANCH.original()() } as *const u32;
    if !branch_ptr.is_null() {
        let branch = unsafe { crate::util::ref_from_memory::<ZTResearchBranch>(branch_ptr) };
        if element_id == 0xfa3 {
            branch.decrease_funding();
        } else {
            branch.increase_funding();
        }
    }
    unsafe { openzt_detour::generated::standalone::UPDATE_INFO_7.original()() };
}

/// Detours `ZTResearchBranch::increaseFunding` (`0x0046c2e0`), `ZTResearchBranch::decreaseFunding` (`0x0061a547`),
/// and `changeFunding` (`0x0046c2b9`).
pub(crate) mod research_funding_detours {
    use openzt_detour::generated::{
        standalone::CHANGE_FUNDING,
        ztresearchbranch::{DECREASE_FUNDING, INCREASE_FUNDING},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::{change_research_funding, ZTResearchBranch};
    use crate::util::ref_from_memory;

    #[detour_mod]
    pub(super) mod detours {
        use super::*;

        #[detour(INCREASE_FUNDING)]
        unsafe extern "thiscall" fn increase_funding(this: *const u32) {
            unsafe { ref_from_memory::<ZTResearchBranch>(this) }.increase_funding();
        }

        #[detour(DECREASE_FUNDING)]
        unsafe extern "thiscall" fn decrease_funding(this: *const u32) {
            unsafe { ref_from_memory::<ZTResearchBranch>(this) }.decrease_funding();
        }

        #[detour(CHANGE_FUNDING)]
        unsafe extern "cdecl" fn change_funding(element_id: i32, _p2: u8, _p3: u32, _p4: u32, _p5: u32, _p6: u32) {
            change_research_funding(element_id);
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise research-funding detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    register_lua_commands();
    #[cfg(not(feature = "vanilla-research-config"))]
    research_allocator_detours::init();
    research_branch_detours::init();
    research_funding_detours::init();
    save::init();
    research_force_research_reimplementation::init();
    research_cheat_reimplementation::init();
    research_program_completion_reimplementation::init();
    research_update_reimplementation::init();
}
