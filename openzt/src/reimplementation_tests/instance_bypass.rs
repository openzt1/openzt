//! Lets several game processes run at once, for sharded battery runs (`OPENZT_TEST_SHARDED=1`).
//!
//! The game refuses a second instance: it creates a named mutex and looks for its own window. With the variable set, the
//! mutex is created anonymous and the window lookup finds nothing, so every process believes it is the only one. Each
//! shard must also be given its own `OPENZT_TEST_LOG` and `OPENZT_TEST_TIMINGS`.

use std::{ffi::c_void, sync::OnceLock};

use retour::GenericDetour;
use tracing::{error, info};
use windows::{
    core::s,
    Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA},
};

type CreateMutex = unsafe extern "system" fn(*const c_void, i32, *const u8) -> isize;
type FindWindow = unsafe extern "system" fn(*const u8, *const u8) -> isize;

static CREATE_MUTEX: OnceLock<GenericDetour<CreateMutex>> = OnceLock::new();
static FIND_WINDOW: OnceLock<GenericDetour<FindWindow>> = OnceLock::new();

unsafe extern "system" fn create_mutex_anonymous(attributes: *const c_void, owner: i32, _name: *const u8) -> isize {
    match CREATE_MUTEX.get() {
        Some(detour) => unsafe { detour.call(attributes, owner, std::ptr::null()) },
        None => 0,
    }
}

unsafe extern "system" fn find_nothing(_class: *const u8, _title: *const u8) -> isize {
    0
}

pub(super) fn init() {
    if std::env::var_os("OPENZT_TEST_SHARDED").is_none() {
        return;
    }
    unsafe {
        let kernel32 = GetModuleHandleA(s!("kernel32.dll")).expect("kernel32 is loaded");
        let user32 = LoadLibraryA(s!("user32.dll")).expect("user32 loads");
        let (Some(create_mutex), Some(find_window)) = (GetProcAddress(kernel32, s!("CreateMutexA")), GetProcAddress(user32, s!("FindWindowA"))) else {
            error!("instance bypass: could not find CreateMutexA/FindWindowA");
            return;
        };
        let create_mutex: CreateMutex = std::mem::transmute(create_mutex);
        let find_window: FindWindow = std::mem::transmute(find_window);
        let result = GenericDetour::new(create_mutex, create_mutex_anonymous).and_then(|detour| {
            let _ = CREATE_MUTEX.set(detour);
            CREATE_MUTEX.get().expect("just set").enable()?;
            let detour = GenericDetour::new(find_window, find_nothing)?;
            let _ = FIND_WINDOW.set(detour);
            FIND_WINDOW.get().expect("just set").enable()
        });
        match result {
            Ok(()) => info!("instance bypass installed"),
            Err(e) => error!("instance bypass failed: {e:?}"),
        }
    }
}
