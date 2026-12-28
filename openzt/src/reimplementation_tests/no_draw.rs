//! Skips on-screen text drawing in test processes (`OPENZT_TEST_NO_DRAW=1`).
//!
//! Loading a zoo renders habitat and guest names through DirectDraw surface device contexts, and creating those contexts
//! contends badly between sharded game processes. Refusing the context makes `IDirectDrawSurface::GetDC` fail, so the game
//! draws nothing. Tests that need drawn pixels cannot run with this set.

use std::{ffi::c_void, sync::OnceLock};

use retour::GenericDetour;
use tracing::{error, info};
use windows::{
    core::s,
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA},
};

/// `D3DKMTCreateDCFromMemory`, which `ddraw` calls to back a surface's device context.
type CreateDc = unsafe extern "system" fn(*mut c_void) -> i32;

const STATUS_UNSUCCESSFUL: i32 = 0xC000_0001_u32 as i32;

static CREATE_DC: OnceLock<GenericDetour<CreateDc>> = OnceLock::new();

unsafe extern "system" fn refuse_dc(_args: *mut c_void) -> i32 {
    STATUS_UNSUCCESSFUL
}

pub(super) fn init() {
    if std::env::var_os("OPENZT_TEST_NO_DRAW").is_none() {
        return;
    }
    unsafe {
        let gdi32 = LoadLibraryA(s!("gdi32.dll")).expect("gdi32 loads");
        let Some(create_dc) = GetProcAddress(gdi32, s!("D3DKMTCreateDCFromMemory")) else {
            error!("no-draw: could not find D3DKMTCreateDCFromMemory");
            return;
        };
        let create_dc: CreateDc = std::mem::transmute(create_dc);
        let result = GenericDetour::new(create_dc, refuse_dc).and_then(|detour| {
            let _ = CREATE_DC.set(detour);
            CREATE_DC.get().expect("just set").enable()
        });
        match result {
            Ok(()) => info!("no-draw: surface device contexts refused"),
            Err(e) => error!("no-draw failed: {e:?}"),
        }
    }
}
