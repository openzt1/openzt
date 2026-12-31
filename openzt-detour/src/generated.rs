// Auto-generated Rust function definitions for Zoo Tycoon
// Generated from Ghidra analysis

#![allow(clippy::type_complexity)]

use std::marker::PhantomData;
use core::ffi::c_void;
use windows::Win32::Foundation::FILETIME;
use glam::i32::IVec3;

use crate::FunctionDef;

// AI_cls_0x404fd6 class functions
pub mod ai_cls_0x404fd6 {
    use super::*;

    pub const TREE_LOWER_BOUND_0X407216: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x00407216, function_type: PhantomData};
    pub const TREE_LOWER_BOUND_0X409922: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u8)> = FunctionDef{address: 0x00409922, function_type: PhantomData};
    pub const TREE_INSERT_HINT_0X40C985: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u8)> = FunctionDef{address: 0x0040c985, function_type: PhantomData};
    pub const TREE_INSERT_HINT_0X4527C8: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const c_void) -> *const u32> = FunctionDef{address: 0x004527c8, function_type: PhantomData};
    pub const TREE_CLEAR_0X500927: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00500927, function_type: PhantomData};
    pub const TREE_CLEAR_0X500937: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00500937, function_type: PhantomData};
}

// AmbientAnim class functions
pub mod ambientanim {
    use super::*;

    pub const COPY_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004fcbad, function_type: PhantomData};
}

// Ambients class functions
pub mod ambients {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x0041e930, function_type: PhantomData};
    pub const PLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0043f445, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004495a3, function_type: PhantomData};
}

// AmbientsGroup class functions
pub mod ambientsgroup {
    use super::*;

    pub const PLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32)> = FunctionDef{address: 0x0043f4d5, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32, *const i32) -> *const u32> = FunctionDef{address: 0x0045067e, function_type: PhantomData};
}

// BF3DPathMove class functions
pub mod bf3dpathmove {
    use super::*;

    pub const RESET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041124f, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00457210, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0045845b, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00492d7a, function_type: PhantomData};
    pub const DO_PROGRESS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x004973d9, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0060409f, function_type: PhantomData};
}

// BF3DSorter class functions
pub mod bf3dsorter {
    use super::*;

    pub const POS_COMPARE: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32) -> u32> = FunctionDef{address: 0x0049f888, function_type: PhantomData};
    pub const SORT_POSITIONS: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const u32)> = FunctionDef{address: 0x0049f91c, function_type: PhantomData};
}

// BFAIMgr class functions
pub mod bfaimgr {
    use super::*;

    pub const F_PLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, *const u32, *const bool, bool) -> bool> = FunctionDef{address: 0x0042296d, function_type: PhantomData};
    pub const F_MOVE_WITH_SOUND_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x004248fa, function_type: PhantomData};
    pub const F_PLAY_TIME_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x00424e7f, function_type: PhantomData};
    pub const F_PLAY_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, i32, *const u32, *const i8, i8) -> bool> = FunctionDef{address: 0x00424ee7, function_type: PhantomData};
    pub const F_MOVE_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, bool) -> u32> = FunctionDef{address: 0x00425533, function_type: PhantomData};
    pub const F_PLAY_PING_PONG_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0042631a, function_type: PhantomData};
    pub const F_PLAY_SET_F: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00426dd4, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004348b7, function_type: PhantomData};
    pub const REMOVE_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00434dcc, function_type: PhantomData};
    pub const F_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, *const i32, *const u8, i32, u32, *const i8, u32, u32) -> bool> = FunctionDef{address: 0x0043646e, function_type: PhantomData};
    pub const F_MOVE_SLOW_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> u32> = FunctionDef{address: 0x00436606, function_type: PhantomData};
    pub const EXECUTE_CALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i32, *const u8) -> u32> = FunctionDef{address: 0x00437ccd, function_type: PhantomData};
    pub const F_PLAY_WITH_SOUND_F: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00438399, function_type: PhantomData};
    pub const F_PLAY_WITH_SOUND: FunctionDef<unsafe extern "stdcall" fn(*const c_void, *const c_void, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004383bb, function_type: PhantomData};
    pub const GET_PATH_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const IVec3, *const u32, bool) -> bool> = FunctionDef{address: 0x0043cea4, function_type: PhantomData};
    pub const F_RANDOM_WALK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x0043d948, function_type: PhantomData};
    pub const F_PLAY_SET: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const c_void, i8, u32) -> bool> = FunctionDef{address: 0x0043ddc1, function_type: PhantomData};
    pub const F_PLAY_SET_PROB_F: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0043df67, function_type: PhantomData};
    pub const F_PLAY_SET_PROB: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const c_void) -> u32> = FunctionDef{address: 0x0043e0d3, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, u32, i8)> = FunctionDef{address: 0x0043f3cd, function_type: PhantomData};
    pub const F_PLAY_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, i8, i8) -> bool> = FunctionDef{address: 0x00440b92, function_type: PhantomData};
    pub const F_PLAY_REVERSE_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x00440c82, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0047b081, function_type: PhantomData};
    pub const F_FLY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, *const c_void, *const i8, i32, i32) -> bool> = FunctionDef{address: 0x00499815, function_type: PhantomData};
    pub const F_FLY_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, i8) -> bool> = FunctionDef{address: 0x00499886, function_type: PhantomData};
    pub const F_FLY_REVERSE_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0049a147, function_type: PhantomData};
    pub const F_PLAY_TAIL_0X4A0663: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x004a0663, function_type: PhantomData};
    pub const F_MOVE_MEDIUM_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> u32> = FunctionDef{address: 0x004a31de, function_type: PhantomData};
    pub const F_MOVE_FAST_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> u32> = FunctionDef{address: 0x004a5310, function_type: PhantomData};
    pub const F_MOVE_REVERSE_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x004a75a7, function_type: PhantomData};
    pub const IS_SLOW_MOVE_FUNCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x004a9b8e, function_type: PhantomData};
    pub const IS_MEDIUM_MOVE_FUNCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x004a9f0d, function_type: PhantomData};
    pub const IS_FAST_MOVE_FUNCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x004aa02f, function_type: PhantomData};
    pub const CHECK_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x004e7dde, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050374b, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00503857, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x0052585e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00525e90, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005267b5, function_type: PhantomData};
    pub const INIT_AIPARAMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005267ec, function_type: PhantomData};
    pub const F_PLAY_SPECIAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, i32, i32, *const i8, *const i32, *const u8) -> bool> = FunctionDef{address: 0x00588f7e, function_type: PhantomData};
    pub const F_PLAY_SPECIAL_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0058a333, function_type: PhantomData};
    pub const LOAD_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> bool> = FunctionDef{address: 0x0058f269, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> u32> = FunctionDef{address: 0x00594450, function_type: PhantomData};
    pub const F_SET_BASE_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0059639b, function_type: PhantomData};
    pub const SEND_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u8, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x0059d94a, function_type: PhantomData};
    pub const F_PLAY_STOP_AT_END_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x005a55a9, function_type: PhantomData};
    pub const F_PLAY_WITH_BASE_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, i8, i8) -> bool> = FunctionDef{address: 0x005a90eb, function_type: PhantomData};
    pub const F_PLAY_SOUND_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x00601a62, function_type: PhantomData};
    pub const F_MOVE_ENTITY_DELTA_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x00601aa5, function_type: PhantomData};
    pub const F_MOVE_ENTITY_SPECIAL_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x00601b73, function_type: PhantomData};
    pub const F_PLAY_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i32, *const u8) -> u32> = FunctionDef{address: 0x00601c7f, function_type: PhantomData};
    pub const F_PLAY_SET_TERRAIN_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x00601d2d, function_type: PhantomData};
    pub const F_HALT_F: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00601da3, function_type: PhantomData};
    pub const F_FACE_DIRECTION_F: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00601dbc, function_type: PhantomData};
    pub const CONVERT_CONSTANT_PARAM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void) -> i32> = FunctionDef{address: 0x00601e0a, function_type: PhantomData};
    pub const GET_PATH_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x00601e1c, function_type: PhantomData};
    pub const CALL_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00601e3e, function_type: PhantomData};
    pub const F_FACE_DIRECTION: FunctionDef<unsafe extern "stdcall" fn(*const c_void, *const u32, *const bool) -> bool> = FunctionDef{address: 0x0060cac6, function_type: PhantomData};
}

// BFAnimCache class functions
pub mod bfanimcache {
    use super::*;

    pub const FIND_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i8) -> *const i8> = FunctionDef{address: 0x00401fdd, function_type: PhantomData};
    pub const GET_KEY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> *const i8> = FunctionDef{address: 0x0040c904, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00419e91, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0052812e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> *const i32> = FunctionDef{address: 0x005283f4, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00528447, function_type: PhantomData};
    pub const DESTROY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057db2e, function_type: PhantomData};
    pub const UNLOAD_ANIMS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0061ca3b, function_type: PhantomData};
}

// BFApp class functions
pub mod bfapp {
    use super::*;

    pub const LOAD_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> u32> = FunctionDef{address: 0x00404e0a, function_type: PhantomData};
    pub const HANDLE_MESSAGES: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00418f4f, function_type: PhantomData};
    pub const WIN_MAIN: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, i32) -> i32> = FunctionDef{address: 0x0041a8bc, function_type: PhantomData};
    pub const BUILD_STRING: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const u32, u32) -> *const u32> = FunctionDef{address: 0x0041ca7f, function_type: PhantomData};
    pub const GET_INSTALLED_EXPANSION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x004ab32c, function_type: PhantomData};
    pub const LOAD_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x004d4071, function_type: PhantomData};
    pub const LOAD_USER_RESOURCE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, *const u32) -> u32> = FunctionDef{address: 0x004f029d, function_type: PhantomData};
    pub const LOAD_BITMAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0052ad73, function_type: PhantomData};
    pub const FIND_INSTANCE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005337e6, function_type: PhantomData};
    pub const INIT_INSTANCE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x005340ba, function_type: PhantomData};
    pub const SET_INSTALLED_EXPANSION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, i8)> = FunctionDef{address: 0x00537198, function_type: PhantomData};
    pub const LOAD_LANG_DLLS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00537333, function_type: PhantomData};
    pub const INIT_WINDOW_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x005376bb, function_type: PhantomData};
    pub const REGISTER_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005378f6, function_type: PhantomData};
    pub const STORE_TYPEDATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0053797b, function_type: PhantomData};
    pub const CREATE_WINDOW_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32, u32)> = FunctionDef{address: 0x00537b37, function_type: PhantomData};
    pub const LOAD_RES_DLLS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00537ee3, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005784f8, function_type: PhantomData};
    pub const EXIT_OVERRIDE_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057de3e, function_type: PhantomData};
    pub const EXIT_OVERRIDE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057e05d, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00587641, function_type: PhantomData};
    pub const DESTROY_WINDOW_CLASS: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x00587661, function_type: PhantomData};
    pub const BUILD_STRING_TAIL_0X589498: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32, u32, u32, u32, u32, u8, u8, u32, u32) -> *const u32> = FunctionDef{address: 0x00589498, function_type: PhantomData};
    pub const GET_SCREEN_CENTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005fd367, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005fd382, function_type: PhantomData};
    pub const LOAD_TYPEDATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005fd3a0, function_type: PhantomData};
    pub const TOGGLE_CURSORS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005fd3d1, function_type: PhantomData};
}

// BFBSCall class functions
pub mod bfbscall {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, i8) -> *const u32> = FunctionDef{address: 0x004109fe, function_type: PhantomData};
    pub const COPY_0X43E90E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0043e90e, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> u8> = FunctionDef{address: 0x00454d93, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004781e9, function_type: PhantomData};
}

// BFBehaviorSet class functions
pub mod bfbehaviorset {
    use super::*;

    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00410948, function_type: PhantomData};
    pub const KILL_CHILD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041396c, function_type: PhantomData};
    pub const EXECUTE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool)> = FunctionDef{address: 0x00435e57, function_type: PhantomData};
    pub const EXECUTE_CALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8)> = FunctionDef{address: 0x00435f0a, function_type: PhantomData};
    pub const EXECUTE_HEAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8)> = FunctionDef{address: 0x00435f9a, function_type: PhantomData};
    pub const EXECUTE_CHILD: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043745f, function_type: PhantomData};
    pub const LOAD_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043c44f, function_type: PhantomData};
    pub const SET_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> bool> = FunctionDef{address: 0x0043c5da, function_type: PhantomData};
    pub const INIT_CHILD: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> bool> = FunctionDef{address: 0x0043de4f, function_type: PhantomData};
    pub const REMOVE_HEAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043e822, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043e9be, function_type: PhantomData};
    pub const SCALAR_DELETING_DESTRUCTOR_0X43EE6D: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const c_void> = FunctionDef{address: 0x0043ee6d, function_type: PhantomData};
    pub const LOAD_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32, i32) -> bool> = FunctionDef{address: 0x0044fb77, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x004551cb, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x004777a7, function_type: PhantomData};
    pub const GET_ULTIMATE_CHILD: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a9901, function_type: PhantomData};
}

// BFCPUSPEED class functions
pub mod bfcpuspeed {
    use super::*;

    pub const GET_CPUSPEED: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00533be4, function_type: PhantomData};
    pub const START_TIMING: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00533cc0, function_type: PhantomData};
    pub const CALC_CPUSPEED: FunctionDef<unsafe extern "stdcall" fn() -> u64> = FunctionDef{address: 0x0053691e, function_type: PhantomData};
}

// BFCategory class functions
pub mod bfcategory {
    use super::*;

    pub const GET_VALUE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x00410ec0, function_type: PhantomData};
    pub const SET_FROM_INT_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32, i32)> = FunctionDef{address: 0x004b40f1, function_type: PhantomData};
    pub const SET_FROM_STRING_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x005977c4, function_type: PhantomData};
}

// BFCogGoal class functions
pub mod bfcoggoal {
    use super::*;

    pub const SET_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0041300b, function_type: PhantomData};
    pub const SET_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32)> = FunctionDef{address: 0x0041303c, function_type: PhantomData};
    pub const SET_IDSUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32)> = FunctionDef{address: 0x0041308d, function_type: PhantomData};
    pub const SET_TILE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004131c8, function_type: PhantomData};
    pub const CLEAR_TARGET_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004131f9, function_type: PhantomData};
    pub const SET: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, *const u32, *const u32)> = FunctionDef{address: 0x0041322b, function_type: PhantomData};
    pub const CLEAR_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00413304, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x0041332f, function_type: PhantomData};
    pub const SET_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00413c2b, function_type: PhantomData};
    pub const SET_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0042e4a1, function_type: PhantomData};
    pub const UPDATE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00436170, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004361a1, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004361d2, function_type: PhantomData};
    pub const VALID_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004361dd, function_type: PhantomData};
    pub const REACHED_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00436207, function_type: PhantomData};
    pub const HAS_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043630e, function_type: PhantomData};
    pub const HAS_TARGET_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004365ed, function_type: PhantomData};
    pub const HAS_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043741d, function_type: PhantomData};
    pub const CLEAR_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043e8f4, function_type: PhantomData};
    pub const CLEAR_SUB_0X43EACC: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043eacc, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00454aaf, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x00478025, function_type: PhantomData};
    pub const GET_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x004971a9, function_type: PhantomData};
    pub const GET_TARGET_GRID_POS_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x004993d7, function_type: PhantomData};
    pub const SET_TARGET_POS_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004a8b97, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f5852, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9be0, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b2465, function_type: PhantomData};
    pub const HAS_TILE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0060342a, function_type: PhantomData};
    pub const GET_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x00603433, function_type: PhantomData};
    pub const SET_TARGET_GRID_POS_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00603451, function_type: PhantomData};
}

// BFConfigFile class functions
pub mod bfconfigfile {
    use super::*;

    pub const GET_STRING_LIST_PTR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8) -> *const c_void> = FunctionDef{address: 0x00405223, function_type: PhantomData};
    pub const GET_STRING_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, *const i8, *const i8) -> *const u32> = FunctionDef{address: 0x00405463, function_type: PhantomData};
    pub const GET_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x004098c1, function_type: PhantomData};
    pub const ATTEMPT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00409ac0, function_type: PhantomData};
    pub const GET_INT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, *const u32) -> bool> = FunctionDef{address: 0x00409c14, function_type: PhantomData};
    pub const GET_KEYS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> *const u32> = FunctionDef{address: 0x00409cf3, function_type: PhantomData};
    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040a5bc, function_type: PhantomData};
    pub const PARSE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32) -> bool> = FunctionDef{address: 0x0040ade7, function_type: PhantomData};
    pub const ATTEMPT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32) -> bool> = FunctionDef{address: 0x0040aeda, function_type: PhantomData};
    pub const ADD_KEY_VAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32, *const u32, *const i8)> = FunctionDef{address: 0x0040af4f, function_type: PhantomData};
    pub const ADD_BLOCK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32, *const u32) -> *const u32> = FunctionDef{address: 0x0040b540, function_type: PhantomData};
    pub const GET_INT_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, *const i8, *const i8) -> *const u32> = FunctionDef{address: 0x004aabb8, function_type: PhantomData};
    pub const ACQUIRE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8)> = FunctionDef{address: 0x004aaf2d, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ab152, function_type: PhantomData};
    pub const GET_FLOAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, *const f32) -> bool> = FunctionDef{address: 0x004b37c3, function_type: PhantomData};
    pub const GET_BLOCKS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004b435e, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> *const u32> = FunctionDef{address: 0x004b4516, function_type: PhantomData};
    pub const GET_INT_IF_PRESENT: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32, u32, *const u32)> = FunctionDef{address: 0x004d3d0f, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> *const i32> = FunctionDef{address: 0x004d56f9, function_type: PhantomData};
    pub const GET_STRING_IF_PRESENT: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32, u32, *const u32)> = FunctionDef{address: 0x0050fc7e, function_type: PhantomData};
    pub const UNRESOLVED_CTOR_0X577588: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00577588, function_type: PhantomData};
    pub const CONSTRUCTOR_2: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x0058e133, function_type: PhantomData};
    pub const GET_FLOAT_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, *const i8, *const i8) -> *const u32> = FunctionDef{address: 0x00591a5a, function_type: PhantomData};
    pub const UNRESOLVED_CTOR_0X5ABD5E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u16, *const u32) -> *const u32> = FunctionDef{address: 0x005abd5e, function_type: PhantomData};
    pub const CONSTRUCTOR_3: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> *const u32> = FunctionDef{address: 0x005fed91, function_type: PhantomData};
    pub const ACQUIRE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x005fedf4, function_type: PhantomData};
}

// BFConfigStringTable class functions
pub mod bfconfigstringtable {
    use super::*;

    pub const DEL_STRING: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x0040a6ad, function_type: PhantomData};
    pub const ADD_STRING: FunctionDef<unsafe extern "cdecl" fn(*const i8, u32) -> u32> = FunctionDef{address: 0x0040ae55, function_type: PhantomData};
}

// BFDiagnostic class functions
pub mod bfdiagnostic {
    use super::*;

    pub const GET_CPUSPEED: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00533a62, function_type: PhantomData};
    pub const GET_MEMORY: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x005368c0, function_type: PhantomData};
}

// BFEntity class functions
pub mod bfentity {
    use super::*;

    pub const NULLSUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x00401115, function_type: PhantomData};
    pub const GET_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0040f8ac, function_type: PhantomData};
    pub const GET_FOOTPRINT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> *const u32> = FunctionDef{address: 0x0040f916, function_type: PhantomData};
    pub const IS_WALKABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0040fbbd, function_type: PhantomData};
    pub const GET_ORIGIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x0040fe0b, function_type: PhantomData};
    pub const DIR_TO_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const bool, *const u32, *const u32) -> u32> = FunctionDef{address: 0x0040ff43, function_type: PhantomData};
    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0040ffc2, function_type: PhantomData};
    pub const SET_WORLD_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00410141, function_type: PhantomData};
    pub const SET_DRAW_DITHERED: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, *const u32)> = FunctionDef{address: 0x0041028c, function_type: PhantomData};
    pub const VF_RETURN1_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u8> = FunctionDef{address: 0x00410cb0, function_type: PhantomData};
    pub const FIND_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const i8> = FunctionDef{address: 0x00410ffe, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00412693, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0041281b, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004128e0, function_type: PhantomData};
    pub const GET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x0041426f, function_type: PhantomData};
    pub const IS_WALKABLE_BY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004147fd, function_type: PhantomData};
    pub const CHECK_AVOID_EDGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004149e6, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041df2e, function_type: PhantomData};
    pub const SET_IS_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool)> = FunctionDef{address: 0x0041e0d9, function_type: PhantomData};
    pub const SET_VISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0041e0f0, function_type: PhantomData};
    pub const IS_REMOVED_UNDO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x0041e1b5, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041e84f, function_type: PhantomData};
    pub const GET_BLOCKING_RECT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0042721a, function_type: PhantomData};
    pub const GET_PLACEMENT_FOOTPRINT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004272d4, function_type: PhantomData};
    pub const CLEAR_BS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004274de, function_type: PhantomData};
    pub const CLEAR_QUEUE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004275bb, function_type: PhantomData};
    pub const CLEAR_BSAND_QUEUE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00427627, function_type: PhantomData};
    pub const GET_ORIGIN_TILE: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> i32> = FunctionDef{address: 0x00429760, function_type: PhantomData};
    pub const GET_INSIDE_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0042b875, function_type: PhantomData};
    pub const SET_QUEUED_CALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, i8, i8) -> bool> = FunctionDef{address: 0x004300f6, function_type: PhantomData};
    pub const SET_QUEUED_CALL_NEW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, u32, u32) -> u32> = FunctionDef{address: 0x004301b7, function_type: PhantomData};
    pub const REPLACE_COLORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00432fc7, function_type: PhantomData};
    pub const DRAW_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00432ff4, function_type: PhantomData};
    pub const GET_SHADOW_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00433d31, function_type: PhantomData};
    pub const GET_COLOR_REP_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00433fbd, function_type: PhantomData};
    pub const UPDATE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434899, function_type: PhantomData};
    pub const IS_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004348b0, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0043494e, function_type: PhantomData};
    pub const SET_STOP_AT_END: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00434aca, function_type: PhantomData};
    pub const SET_BS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, i8, i8, i32) -> bool> = FunctionDef{address: 0x0043c6c5, function_type: PhantomData};
    pub const DRAW_SHADOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x0043f81c, function_type: PhantomData};
    pub const SET_DIRECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004403ea, function_type: PhantomData};
    pub const FIND_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const i32> = FunctionDef{address: 0x004408b4, function_type: PhantomData};
    pub const GET_ICON_ZOOM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004440cc, function_type: PhantomData};
    pub const VF_RETURN1_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x00446995, function_type: PhantomData};
    pub const GET_ENTITY_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004470e0, function_type: PhantomData};
    pub const SET_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00449215, function_type: PhantomData};
    pub const GET_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0044a3f6, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0044f866, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00477998, function_type: PhantomData};
    pub const FORCE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00485580, function_type: PhantomData};
    pub const MORPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004865c4, function_type: PhantomData};
    pub const CALC_SHADOW_WORLD_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00492def, function_type: PhantomData};
    pub const GET_UNDERWATER_SECTION_ANIM: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const c_void> = FunctionDef{address: 0x00496a03, function_type: PhantomData};
    pub const DRAW_UNDERWATER_SECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00496b99, function_type: PhantomData};
    pub const GET_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00498d30, function_type: PhantomData};
    pub const SET_BSNEW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, i8, i8, i32) -> bool> = FunctionDef{address: 0x004a7e94, function_type: PhantomData};
    pub const IS_ON_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004e16f1, function_type: PhantomData};
    pub const DRAW_SELECTION_GRAPHIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x004ed85d, function_type: PhantomData};
    pub const SET_DRAW_SELECTION_GRAPHIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x004ede8c, function_type: PhantomData};
    pub const SET_SELECTED: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004ee29a, function_type: PhantomData};
    pub const SEND_EVENT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32, u32, u32, u32)> = FunctionDef{address: 0x004f2bd5, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004f421f, function_type: PhantomData};
    pub const DESTROY_SELECTION_GRAPHICS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005028c5, function_type: PhantomData};
    pub const SNAP_TO_GRID: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00505763, function_type: PhantomData};
    pub const INIT_SELECTION_GRAPHICS: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0051efcd, function_type: PhantomData};
    pub const SEND_EVENT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32, u32, u32, u32)> = FunctionDef{address: 0x0059df63, function_type: PhantomData};
    pub const GET_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x005af392, function_type: PhantomData};
    pub const DRAW_SHADOW_TAIL_0X5B8123: FunctionDef<unsafe extern "stdcall" fn(u32, *const c_void, u32, u32, u32, *const u32, u32, u32, *const u32, *const u32, u32, u32, u32, u32, u32)> = FunctionDef{address: 0x005b8123, function_type: PhantomData};
    pub const GET_IDLE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x005ff91c, function_type: PhantomData};
    pub const GET_ICON_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005ff92b, function_type: PhantomData};
    pub const IS_SNAP_TO_GROUND: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x005ff936, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005ff93d, function_type: PhantomData};
    pub const DRAW_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, f32)> = FunctionDef{address: 0x005ff95b, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x005ff9e8, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005ff9eb, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005ffa19, function_type: PhantomData};
}

// BFEntityType class functions
pub mod bfentitytype {
    use super::*;

    pub const GET_ANIMATIONS_AIFILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401fc8, function_type: PhantomData};
    pub const FIND_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> *const i8> = FunctionDef{address: 0x00402062, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x00402232, function_type: PhantomData};
    pub const IS_USER_TYPE_ID: FunctionDef<unsafe extern "cdecl" fn(i32) -> bool> = FunctionDef{address: 0x00404cb4, function_type: PhantomData};
    pub const IS_USER_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004055e2, function_type: PhantomData};
    pub const GET_SOUNDS_AIFILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00405ec4, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0040cf82, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0040fb6a, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> *const i32> = FunctionDef{address: 0x00412669, function_type: PhantomData};
    pub const GET_BASE_ANIM: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> *const i8> = FunctionDef{address: 0x00412ac4, function_type: PhantomData};
    pub const IS_WALKABLE_BY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004147b5, function_type: PhantomData};
    pub const LOAD_BSFUNCTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x004166fe, function_type: PhantomData};
    pub const GET_SOUND_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x00430835, function_type: PhantomData};
    pub const LOAD_BSFUNCTIONS_PREFIX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x0043c83e, function_type: PhantomData};
    pub const FIND_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> *const i32> = FunctionDef{address: 0x0044084b, function_type: PhantomData};
    pub const LOAD_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b456c, function_type: PhantomData};
    pub const LOAD_ANIMATIONS_PREFIX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x004b4622, function_type: PhantomData};
    pub const LOAD_SOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b473f, function_type: PhantomData};
    pub const GET_INT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const i32, *const u32, bool) -> bool> = FunctionDef{address: 0x004b4803, function_type: PhantomData};
    pub const GET_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const i8, *const u32, bool) -> bool> = FunctionDef{address: 0x004b486c, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32) -> *const i16> = FunctionDef{address: 0x004b4903, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b4c2a, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004b4d8c, function_type: PhantomData};
    pub const LOAD_ICONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004b4da2, function_type: PhantomData};
    pub const GET_ARRAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const i32, *const u32, bool) -> bool> = FunctionDef{address: 0x004b557b, function_type: PhantomData};
    pub const LOAD_ANIMATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004bae0a, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004bae81, function_type: PhantomData};
    pub const LOAD_COLOR_REP_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u32) -> u32> = FunctionDef{address: 0x004bb159, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const i8) -> *const u32> = FunctionDef{address: 0x004be045, function_type: PhantomData};
    pub const SET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8)> = FunctionDef{address: 0x004be24e, function_type: PhantomData};
    pub const SET_SUBTYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004be30f, function_type: PhantomData};
    pub const CHECK_TYPE: FunctionDef<unsafe extern "cdecl" fn(u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x004be3ec, function_type: PhantomData};
    pub const NUM_ICONS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004e9e68, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004e9e74, function_type: PhantomData};
    pub const GET_UNIT_COUNT: FunctionDef<unsafe extern "cdecl" fn(*const c_void, bool) -> i32> = FunctionDef{address: 0x004f6cc5, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00500783, function_type: PhantomData};
    pub const UNLOAD_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005008bb, function_type: PhantomData};
    pub const UNLOAD_ANIMATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005008e7, function_type: PhantomData};
    pub const UNLOAD_SOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005008fe, function_type: PhantomData};
    pub const LOAD_USER_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x00597337, function_type: PhantomData};
    pub const CONVERT_STRING_TO_ID: FunctionDef<unsafe extern "cdecl" fn(*const u8) -> i32> = FunctionDef{address: 0x0059779f, function_type: PhantomData};
    pub const CONVERT_LIST_TO_INTS: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32)> = FunctionDef{address: 0x00597886, function_type: PhantomData};
    pub const SET_AVAILABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a111d, function_type: PhantomData};
    pub const SET_CHARACTERISTIC: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, i32)> = FunctionDef{address: 0x005b0fa3, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32)> = FunctionDef{address: 0x005fe1a1, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x005fe1a4, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005fe1c2, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005fe1c8, function_type: PhantomData};
    pub const GET_USER_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32) -> *const i32> = FunctionDef{address: 0x005fe1ea, function_type: PhantomData};
    pub const GET_BASE_USER_ID: FunctionDef<unsafe extern "cdecl" fn(i32) -> i32> = FunctionDef{address: 0x005fe25c, function_type: PhantomData};
    pub const GET_USER_DATA_INDEX: FunctionDef<unsafe extern "cdecl" fn(u32) -> u8> = FunctionDef{address: 0x005fe27a, function_type: PhantomData};
    pub const OPERATOR_LT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> bool> = FunctionDef{address: 0x005fe2b5, function_type: PhantomData};
}

// BFEvent class functions
pub mod bfevent {
    use super::*;

    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00485f08, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059d862, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0059d8be, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0060182e, function_type: PhantomData};
    pub const COPY_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x00605aec, function_type: PhantomData};
}

// BFEventInfo class functions
pub mod bfeventinfo {
    use super::*;

    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00485e31, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059d86a, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00601768, function_type: PhantomData};
}

// BFEventListenerInterface class functions
pub mod bfeventlistenerinterface {
    use super::*;

    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32, u32, u8)> = FunctionDef{address: 0x0043f3aa, function_type: PhantomData};
    pub const SEND_EVENT_0: FunctionDef<unsafe extern "thiscall" fn(*const i32, u16, u32, u8, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x0059d90e, function_type: PhantomData};
    pub const SEND_EVENT_1: FunctionDef<unsafe extern "thiscall" fn(*const i32, u16, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x0059da9f, function_type: PhantomData};
}

// BFEventMgr class functions
pub mod bfeventmgr {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00434d64, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, i32, i8)> = FunctionDef{address: 0x0043f3ea, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0047afa5, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00525f3e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052603f, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00594d17, function_type: PhantomData};
    pub const POST_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0059d9e0, function_type: PhantomData};
}

// BFFont class functions
pub mod bffont {
    use super::*;

    pub const CREATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32) -> u32> = FunctionDef{address: 0x00510102, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00620bfa, function_type: PhantomData};
}

// BFFontCache class functions
pub mod bffontcache {
    use super::*;

    pub const REMOVE_FONT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x005032a6, function_type: PhantomData};
    pub const GET_FONT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32) -> *const i32> = FunctionDef{address: 0x00510001, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x0057e72c, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00624926, function_type: PhantomData};
}

// BFFontDescription class functions
pub mod bffontdescription {
    use super::*;

    pub const GET_HEIGHT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00418d4a, function_type: PhantomData};
    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050241b, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00503364, function_type: PhantomData};
    pub const GET_AVG_CHAR_WIDTH_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00510668, function_type: PhantomData};
    pub const GET_HEIGHT_1: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x00511c74, function_type: PhantomData};
    pub const GET_AVG_CHAR_WIDTH_1: FunctionDef<unsafe extern "cdecl" fn(u8, u8, u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x00511cc2, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const i16> = FunctionDef{address: 0x00511d39, function_type: PhantomData};
}

// BFFreeMove class functions
pub mod bffreemove {
    use super::*;

    pub const VF_RETURN1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u8> = FunctionDef{address: 0x00454e84, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004587e8, function_type: PhantomData};
    pub const DO_PROGRESS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00499a64, function_type: PhantomData};
}

// BFFunctionCall class functions
pub mod bffunctioncall {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402417, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00410a7a, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32) -> bool> = FunctionDef{address: 0x0044fdd1, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00477ec3, function_type: PhantomData};
}

// BFGameApp class functions
pub mod bfgameapp {
    use super::*;

    pub const GET_GRAPHICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00401380, function_type: PhantomData};
    pub const HANDLE_MESSAGES: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00418f97, function_type: PhantomData};
    pub const DO_EACH_LOOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041a5ff, function_type: PhantomData};
    pub const RESTART_GRAPHICS_MGR: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x004ca9a4, function_type: PhantomData};
    pub const TOGGLE_FULLSCREEN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d603b, function_type: PhantomData};
    pub const RESIZE_APP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x004d6ce5, function_type: PhantomData};
    pub const INIT_INSTANCE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i8, *const i8) -> u32> = FunctionDef{address: 0x00533552, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005786fb, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057de27, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00604487, function_type: PhantomData};
    pub const INIT_INSTANCE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x00620686, function_type: PhantomData};
    pub const GET_UPDATE_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0062069f, function_type: PhantomData};
    pub const INIT_INSTANCE_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32, u32)> = FunctionDef{address: 0x006206a3, function_type: PhantomData};
    pub const LOAD_TYPEDATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x006206d4, function_type: PhantomData};
    pub const GET_UPDATE_HANDLER: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const u32> = FunctionDef{address: 0x00620708, function_type: PhantomData};
    pub const INC_SIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00620745, function_type: PhantomData};
    pub const DEC_SIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00620762, function_type: PhantomData};
    pub const RESET_SIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00620792, function_type: PhantomData};
}

// BFGameMgr class functions
pub mod bfgamemgr {
    use super::*;

    pub const UPDATE_SIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0043529d, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047aca5, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x00527a6f, function_type: PhantomData};
    pub const SET_NEW_GAME_DEFAULTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x00591a50, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00594cba, function_type: PhantomData};
}

// BFGoal class functions
pub mod bfgoal {
    use super::*;

    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041226c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004139fd, function_type: PhantomData};
    pub const RESET: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, *const u32)> = FunctionDef{address: 0x00422034, function_type: PhantomData};
    pub const SET_GOAL_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0042224d, function_type: PhantomData};
    pub const CHECK_DURATION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0042323d, function_type: PhantomData};
    pub const SET_GOAL_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0042e517, function_type: PhantomData};
    pub const SET_DURATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0042e8fc, function_type: PhantomData};
    pub const GET_TARGET_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043031a, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043679e, function_type: PhantomData};
    pub const GET_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004367db, function_type: PhantomData};
    pub const IS_VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004367e2, function_type: PhantomData};
    pub const GET_GOAL_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004367f9, function_type: PhantomData};
    pub const REACHED_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00436806, function_type: PhantomData};
    pub const GET_SUB_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043680e, function_type: PhantomData};
    pub const SET_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0043e99b, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043ed3e, function_type: PhantomData};
    pub const CLEAR_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004406b9, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004781e5, function_type: PhantomData};
    pub const HAS_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00498ced, function_type: PhantomData};
    pub const GET_GOAL_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a4bb0, function_type: PhantomData};
    pub const SET_GOAL_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x004a722c, function_type: PhantomData};
    pub const RESET_SUB_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, *const u32)> = FunctionDef{address: 0x004a8b25, function_type: PhantomData};
    pub const RESET_SUB_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const IVec3)> = FunctionDef{address: 0x00508410, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b2492, function_type: PhantomData};
    pub const GET_SUB_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00603fd6, function_type: PhantomData};
    pub const SET_GOAL_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00603fdd, function_type: PhantomData};
    pub const GET_GOAL_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x00603ff2, function_type: PhantomData};
    pub const GET_GOAL_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x00604021, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00604185, function_type: PhantomData};
}

// BFGoalFactory class functions
pub mod bfgoalfactory {
    use super::*;

    pub const CREATE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413aa7, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413bec, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00502904, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const c_void> = FunctionDef{address: 0x00603e6b, function_type: PhantomData};
}

// BFHelpTopic class functions
pub mod bfhelptopic {
    use super::*;

    pub const COMPARE_LT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8)> = FunctionDef{address: 0x00513e81, function_type: PhantomData};
}

// BFIniFile class functions
pub mod bfinifile {
    use super::*;

    pub const GET_FILE_NAME: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0041b3f7, function_type: PhantomData};
    pub const READ: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32) -> u32> = FunctionDef{address: 0x0041b55d, function_type: PhantomData};
    pub const WRITE: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, i32)> = FunctionDef{address: 0x004b298d, function_type: PhantomData};
}

// BFLog class functions
pub mod bflog {
    use super::*;

    pub const LOG_MESSAGE: FunctionDef<unsafe extern "cdecl" fn(*const i8, i32, i32, i8, i32, u32, *const u8)> = FunctionDef{address: 0x00401363, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "cdecl" fn(u32, u32, i32, i32, i32, u32, i8, *const u8)> = FunctionDef{address: 0x00401386, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "cdecl" fn(u32, u32, i32, i32, u32, *const u8)> = FunctionDef{address: 0x0040514d, function_type: PhantomData};
    pub const FORMAT_LOG_MESSAGE: FunctionDef<unsafe extern "cdecl" fn(*const i8, *const i8) -> i32> = FunctionDef{address: 0x0040667d, function_type: PhantomData};
    pub const PROCESS_LOG_OPTIONS: FunctionDef<unsafe extern "cdecl" fn(i8, u32)> = FunctionDef{address: 0x0052b94a, function_type: PhantomData};
    pub const WRITE_LOG_MESSAGE: FunctionDef<unsafe extern "cdecl" fn(*const u8)> = FunctionDef{address: 0x0052b9a2, function_type: PhantomData};
    pub const SET_LOG_LEVEL: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0052ba7b, function_type: PhantomData};
    pub const WRITE_LOG_TO_FILE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x006033ba, function_type: PhantomData};
}

// BFMap class functions
pub mod bfmap {
    use super::*;

    pub const WORLD_TO_VIRTUAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0040f041, function_type: PhantomData};
    pub const IS_IN_BOUNDS_0X40F125: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> u32> = FunctionDef{address: 0x0040f125, function_type: PhantomData};
    pub const TILE_TO_WORLD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0040f26c, function_type: PhantomData};
    pub const WORLD_TO_TILE: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0040fa48, function_type: PhantomData};
    pub const GET_NEIGHBOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> u32> = FunctionDef{address: 0x0040fa92, function_type: PhantomData};
    pub const GET_TILE_AT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> i32> = FunctionDef{address: 0x0040fd02, function_type: PhantomData};
    pub const GET_HEIGHT_ABOVE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> i32> = FunctionDef{address: 0x00410183, function_type: PhantomData};
    pub const GET_DIRECTION_0: FunctionDef<unsafe extern "stdcall" fn(i32, i32) -> i32> = FunctionDef{address: 0x00411654, function_type: PhantomData};
    pub const GET_DIRECTION_1: FunctionDef<unsafe extern "stdcall" fn(*const IVec3) -> i32> = FunctionDef{address: 0x004116a9, function_type: PhantomData};
    pub const DISTANCE_CARTESIAN: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0041180a, function_type: PhantomData};
    pub const DISTANCE_CARTESIAN_SQUARED: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x004118b1, function_type: PhantomData};
    pub const ADD_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004137df, function_type: PhantomData};
    pub const VALIDATE_NOT_BLOCKED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x00413f43, function_type: PhantomData};
    pub const VALIDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32, i8) -> u32> = FunctionDef{address: 0x004140c6, function_type: PhantomData};
    pub const GET_COLLISION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const i32, *const u32) -> bool> = FunctionDef{address: 0x00414852, function_type: PhantomData};
    pub const GET_NEIGHBORS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004171a1, function_type: PhantomData};
    pub const REMOVE_SHADOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004204bd, function_type: PhantomData};
    pub const REMOVE_OVERLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00420594, function_type: PhantomData};
    pub const GET_ALL_NEIGHBORS_0X420E06: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const IVec3, i32) -> *const c_void> = FunctionDef{address: 0x00420e06, function_type: PhantomData};
    pub const GET_NEAREST_DIRECTION_0: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x00426c39, function_type: PhantomData};
    pub const GET_PROPER_DIRECTION: FunctionDef<unsafe extern "stdcall" fn(*const c_void, i32, i32) -> *const c_void> = FunctionDef{address: 0x0042b79a, function_type: PhantomData};
    pub const GET_PROPER_DIRECTION_TAIL_0X42BACA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u8, u8, u32, u32, u8, u8, u32) -> *const c_void> = FunctionDef{address: 0x0042baca, function_type: PhantomData};
    pub const GET_SUBTILE_QUADRANT: FunctionDef<unsafe extern "stdcall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042ee07, function_type: PhantomData};
    pub const GET_NEIGHBOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> u32> = FunctionDef{address: 0x00432236, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x00432dcd, function_type: PhantomData};
    pub const GET_SELECTION_FOR_DRAWING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x00432e32, function_type: PhantomData};
    pub const VIRTUAL_TO_SCREEN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0043412e, function_type: PhantomData};
    pub const GET_TURNING_DIRECTION: FunctionDef<unsafe extern "stdcall" fn(i32, i32, *const u32) -> i32> = FunctionDef{address: 0x0043a28c, function_type: PhantomData};
    pub const GET_NEIGHBORS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, i32) -> *const u32> = FunctionDef{address: 0x0043d464, function_type: PhantomData};
    pub const VALIDATE_NEIGHBORS_TO_ME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, i8) -> u32> = FunctionDef{address: 0x0043d5c7, function_type: PhantomData};
    pub const VALIDATE_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const u32, bool) -> bool> = FunctionDef{address: 0x0043d687, function_type: PhantomData};
    pub const IS_CLOSE_DIRECTION: FunctionDef<unsafe extern "stdcall" fn(u32, i32) -> bool> = FunctionDef{address: 0x0043e511, function_type: PhantomData};
    pub const REMOVE_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004402ed, function_type: PhantomData};
    pub const GET_NEIGHBOR_2: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32, u32, i32) -> *const i32> = FunctionDef{address: 0x0044048b, function_type: PhantomData};
    pub const GET_NEAREST_DIRECTION_1: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> i32> = FunctionDef{address: 0x00440b46, function_type: PhantomData};
    pub const VIRTUAL_TO_WORLD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x004441ab, function_type: PhantomData};
    pub const SET_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x004446f9, function_type: PhantomData};
    pub const GET_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const u32)> = FunctionDef{address: 0x004447e5, function_type: PhantomData};
    pub const ADD_EDGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> bool> = FunctionDef{address: 0x0044d4f8, function_type: PhantomData};
    pub const SAVE_TILE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00459245, function_type: PhantomData};
    pub const ADJUST_CELL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool) -> bool> = FunctionDef{address: 0x0045d935, function_type: PhantomData};
    pub const ADJUST_CELL_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, u32)> = FunctionDef{address: 0x0045e04e, function_type: PhantomData};
    pub const TILE_IN_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0045e3c0, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004625af, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00479a1a, function_type: PhantomData};
    pub const ADJUST_LEFT_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, u32)> = FunctionDef{address: 0x00481fa1, function_type: PhantomData};
    pub const ADJUST_TOP_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, u32)> = FunctionDef{address: 0x00482050, function_type: PhantomData};
    pub const ADJUST_BOTTOM_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, u32)> = FunctionDef{address: 0x004820ff, function_type: PhantomData};
    pub const ADJUST_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32)> = FunctionDef{address: 0x004821ae, function_type: PhantomData};
    pub const ADJUST_RIGHT_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, u32)> = FunctionDef{address: 0x004822ab, function_type: PhantomData};
    pub const GET_CHANGED_TERRAIN_BOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32, *const i32, i8)> = FunctionDef{address: 0x004828a1, function_type: PhantomData};
    pub const RESTORE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00482978, function_type: PhantomData};
    pub const COPY_FULL_TO_SINGLE_TILE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00488fc7, function_type: PhantomData};
    pub const GET_CHANGED_ELEVATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004891d3, function_type: PhantomData};
    pub const VALIDATE_SELECTION_TAIL_0X4892F2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004892f2, function_type: PhantomData};
    pub const VALIDATE_SELECTION_TAIL_0X489303: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u32, u32, u32, u32, u32, u32, u32)> = FunctionDef{address: 0x00489303, function_type: PhantomData};
    pub const ARE_NEIGHBORS: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0048b2c3, function_type: PhantomData};
    pub const SET_HEIGHT_ABOVE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32)> = FunctionDef{address: 0x00492a9f, function_type: PhantomData};
    pub const DRAW_SORTER_ENTITY: FunctionDef<unsafe extern "stdcall" fn(*const i32)> = FunctionDef{address: 0x004a7272, function_type: PhantomData};
    pub const MOVE_ENTITY: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x004a746a, function_type: PhantomData};
    pub const GET_EXTRA_VIRTUAL_SCREEN_REGION_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x004aebc6, function_type: PhantomData};
    pub const SET_ROTATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004af127, function_type: PhantomData};
    pub const COMPUTE_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004af165, function_type: PhantomData};
    pub const SET_ZOOM: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004af19c, function_type: PhantomData};
    pub const SCREEN_TO_WORLD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32)> = FunctionDef{address: 0x004b032e, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6b83, function_type: PhantomData};
    pub const SET_MAP_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i8)> = FunctionDef{address: 0x004c84d3, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> bool> = FunctionDef{address: 0x004c8782, function_type: PhantomData};
    pub const UPDATE_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x004d9c0f, function_type: PhantomData};
    pub const GET_TERRAIN_PAINT_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> f32> = FunctionDef{address: 0x004dc8a4, function_type: PhantomData};
    pub const VALIDATE_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004dccf6, function_type: PhantomData};
    pub const CAN_ADD_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> bool> = FunctionDef{address: 0x004dd8e8, function_type: PhantomData};
    pub const GET_BLOCKING_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const i32, *const c_void) -> bool> = FunctionDef{address: 0x004dfc95, function_type: PhantomData};
    pub const ADD_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> bool> = FunctionDef{address: 0x004f3e7d, function_type: PhantomData};
    pub const CAN_ADD_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, bool, *const u32) -> bool> = FunctionDef{address: 0x004f7fbd, function_type: PhantomData};
    pub const CAN_PAINT: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const i32) -> bool> = FunctionDef{address: 0x004f8f0b, function_type: PhantomData};
    pub const PAINT_CELL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, bool) -> bool> = FunctionDef{address: 0x004f8fd8, function_type: PhantomData};
    pub const ADD_SHADOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x004fc088, function_type: PhantomData};
    pub const ADD_OVERLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x004fc42e, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004fe639, function_type: PhantomData};
    pub const REMOVE_EDGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004ffdd8, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057cf19, function_type: PhantomData};
    pub const GET_PROPER_DIRECTION_TAIL_0X5AE1A9: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u8, u8, u32, u32, u8, u32, u32) -> *const c_void> = FunctionDef{address: 0x005ae1a9, function_type: PhantomData};
    pub const VALIDATE_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b302a, function_type: PhantomData};
    pub const CLEAR_TILE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x005b342e, function_type: PhantomData};
    pub const GET_ALL_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005b3835, function_type: PhantomData};
    pub const CLEAR_SAVED_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00600414, function_type: PhantomData};
    pub const MOVE_ENTITY_DELTA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32)> = FunctionDef{address: 0x006005c3, function_type: PhantomData};
    pub const WORLD_TO_TILE_PTR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const u32> = FunctionDef{address: 0x00612a0a, function_type: PhantomData};
    pub const WORLD_TO_TILE_OFFSET: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x00612a60, function_type: PhantomData};
}

// BFMgr class functions
pub mod bfmgr {
    use super::*;

    pub const LOOKUP: FunctionDef<unsafe extern "cdecl" fn(*const i8, bool) -> u32> = FunctionDef{address: 0x004bdd7a, function_type: PhantomData};
    pub const CREATE_MANAGER: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> u32> = FunctionDef{address: 0x004bdd91, function_type: PhantomData};
    pub const REGISTERIT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x005770e5, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057d7f5, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057daf1, function_type: PhantomData};
}

// BFMove class functions
pub mod bfmove {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00412ece, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004277a3, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004277aa, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435c42, function_type: PhantomData};
}

// BFMoveFactory class functions
pub mod bfmovefactory {
    use super::*;

    pub const CREATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00412eec, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00502938, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050293f, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00527f17, function_type: PhantomData};
}

// BFMoveMod class functions
pub mod bfmovemod {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435c0b, function_type: PhantomData};
    pub const RESET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043d286, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> u32> = FunctionDef{address: 0x00456f0a, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004773db, function_type: PhantomData};
    pub const RESET_0X48BF7D: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048bf7d, function_type: PhantomData};
}

// BFOldGoal class functions
pub mod bfoldgoal {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413ba8, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00436244, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0043ec54, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0043ec5e, function_type: PhantomData};
    pub const DESTRUCTOR_2: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0043ec81, function_type: PhantomData};
}

// BFOldSubGoal class functions
pub mod bfoldsubgoal {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413a87, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004361e8, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0043ebf0, function_type: PhantomData};
}

// BFOverlay class functions
pub mod bfoverlay {
    use super::*;

    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00420565, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00420589, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0045024d, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a7ee, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004fc391, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004fc3cd, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00624292, function_type: PhantomData};
}

// BFOverlayType class functions
pub mod bfoverlaytype {
    use super::*;

    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040fdd6, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa774, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051cd5e, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cc7a, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x0062424c, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0062426a, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00624270, function_type: PhantomData};
}

// BFPathFinder class functions
pub mod bfpathfinder {
    use super::*;

    pub const CLEAR_LISTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041194a, function_type: PhantomData};
    pub const MAKE_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00411a56, function_type: PhantomData};
    pub const FIND_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, i32, i8) -> u32> = FunctionDef{address: 0x00414d3f, function_type: PhantomData};
    pub const GET_NODE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> *const f64> = FunctionDef{address: 0x00414f76, function_type: PhantomData};
    pub const VALIDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3, *const u32) -> u32> = FunctionDef{address: 0x00414fef, function_type: PhantomData};
    pub const DO_ZCHILDREN: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, i32)> = FunctionDef{address: 0x0041501c, function_type: PhantomData};
    pub const DO_CHILDREN: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x0041511e, function_type: PhantomData};
    pub const ESTIMATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const IVec3, *const u32) -> f64> = FunctionDef{address: 0x00415247, function_type: PhantomData};
    pub const GET_BEST_NODE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004152ca, function_type: PhantomData};
    pub const DO_CHILD: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32, u32)> = FunctionDef{address: 0x0041538f, function_type: PhantomData};
    pub const COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3, *const u32) -> f64> = FunctionDef{address: 0x004153e3, function_type: PhantomData};
    pub const ADD_OPEN_NODE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004155b8, function_type: PhantomData};
    pub const MAKE_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0041580f, function_type: PhantomData};
    pub const GET_PENULTIMATE_POS: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0042bb16, function_type: PhantomData};
    pub const SET_NODE_MAX: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004c680d, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00503905, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005265a6, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> *const u32> = FunctionDef{address: 0x0052669c, function_type: PhantomData};
}

// BFPathFinderInfo class functions
pub mod bfpathfinderinfo {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0052609a, function_type: PhantomData};
    pub const GET: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00526573, function_type: PhantomData};
}

// BFPathMove class functions
pub mod bfpathmove {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00412f52, function_type: PhantomData};
    pub const TILES_EQUAL_0X414226: FunctionDef<unsafe extern "stdcall" fn(i32, i32) -> u32> = FunctionDef{address: 0x00414226, function_type: PhantomData};
    pub const DO_PROGRESS_TAIL_0X42706E: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0042706e, function_type: PhantomData};
    pub const DO_PROGRESS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i8> = FunctionDef{address: 0x00439cee, function_type: PhantomData};
    pub const DO_PROGRESS_TAIL_0X5C141B: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x005c141b, function_type: PhantomData};
}

// BFPathTypeInfo class functions
pub mod bfpathtypeinfo {
    use super::*;

    pub const BFPATH_TYPE_INFO_0X602EA2: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00602ea2, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x0060e901, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0060ea62, function_type: PhantomData};
}

// BFPos class functions
pub mod bfpos {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const IVec3, u32, u32, u32) -> *const u32> = FunctionDef{address: 0x0040f0ea, function_type: PhantomData};
}

// BFRegistry class functions
pub mod bfregistry {
    use super::*;

    pub const GET: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004bdca9, function_type: PhantomData};
    pub const FIND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i32, *const i32) -> u32> = FunctionDef{address: 0x004bdcbf, function_type: PhantomData};
    pub const PTR_GET: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, bool) -> u32> = FunctionDef{address: 0x004bdd22, function_type: PhantomData};
    pub const REG: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x0057766f, function_type: PhantomData};
}

// BFResource class functions
pub mod bfresource {
    use super::*;

    pub const SET_HANDLE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00402ded, function_type: PhantomData};
    pub const RELEASE_0: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x00402e14, function_type: PhantomData};
    pub const SET_HANDLE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00402e1d, function_type: PhantomData};
    pub const RELEASE_0X402F43: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x00402f43, function_type: PhantomData};
    pub const SET_HANDLE_0X402F4C: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00402f4c, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00403891, function_type: PhantomData};
    pub const SET_HANDLE_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004038af, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> bool> = FunctionDef{address: 0x004047f4, function_type: PhantomData};
    pub const SET_HANDLE_3: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00404812, function_type: PhantomData};
    pub const RELEASE_1: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004072b0, function_type: PhantomData};
    pub const SET_HANDLE_4: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004072b9, function_type: PhantomData};
    pub const SET_HANDLE_5: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00407306, function_type: PhantomData};
    pub const RELEASE_2: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x0040bc8a, function_type: PhantomData};
    pub const SET_HANDLE_6: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0040bc93, function_type: PhantomData};
    pub const SET_HANDLE_0X40C495: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0040c495, function_type: PhantomData};
    pub const CREATE_MEMORY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32, u32, i8)> = FunctionDef{address: 0x004ad366, function_type: PhantomData};
    pub const FIND_0: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32, u32) -> *const c_void> = FunctionDef{address: 0x004b41f2, function_type: PhantomData};
    pub const FIND_1: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32) -> *const c_void> = FunctionDef{address: 0x004bf910, function_type: PhantomData};
    pub const RELEASE_0X5015F5: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x005015f5, function_type: PhantomData};
    pub const SET_HANDLE_0X5015FE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x005015fe, function_type: PhantomData};
    pub const SHUTDOWN: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057e084, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i16)> = FunctionDef{address: 0x005fed7c, function_type: PhantomData};
}

// BFResourceDir class functions
pub mod bfresourcedir {
    use super::*;

    pub const FIND_FILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> *const u8> = FunctionDef{address: 0x00403a59, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00403b82, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, bool) -> u32> = FunctionDef{address: 0x00404926, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00404fc8, function_type: PhantomData};
    pub const FIND_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u8, *const u8) -> *const i32> = FunctionDef{address: 0x004b9e9f, function_type: PhantomData};
    pub const FIND_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8) -> *const i32> = FunctionDef{address: 0x004bfc2f, function_type: PhantomData};
    pub const FIND_TAIL_0X4BFDE8: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u32, u32, u32, u8, u8, u32, u32, u8, u32, u32) -> *const u8> = FunctionDef{address: 0x004bfde8, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004cbe92, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004cbff4, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> *const u32> = FunctionDef{address: 0x00529464, function_type: PhantomData};
    pub const TREE_SEARCH: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const i32, i8, *const u8) -> *const c_void> = FunctionDef{address: 0x00529796, function_type: PhantomData};
    pub const NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x006030a0, function_type: PhantomData};
    pub const INDEX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x006030a4, function_type: PhantomData};
}

// BFResourceLoader class functions
pub mod bfresourceloader {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00602f45, function_type: PhantomData};
}

// BFResourceMgr class functions
pub mod bfresourcemgr {
    use super::*;

    pub const GET: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00402e76, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00403817, function_type: PhantomData};
    pub const GET_RESOURCE_PTR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> i32> = FunctionDef{address: 0x004038f5, function_type: PhantomData};
    pub const MAKE_NAME: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> u32> = FunctionDef{address: 0x00403993, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> u32> = FunctionDef{address: 0x00404855, function_type: PhantomData};
    pub const CREATE_MEMORY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32, u32, i8) -> *const u32> = FunctionDef{address: 0x004ad2fc, function_type: PhantomData};
    pub const FIND_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, u32, u32) -> *const c_void> = FunctionDef{address: 0x004b9a40, function_type: PhantomData};
    pub const FIND_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, u32) -> *const c_void> = FunctionDef{address: 0x004bf92b, function_type: PhantomData};
    pub const ADD_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0052870b, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052903f, function_type: PhantomData};
    pub const SHUTDOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057e0c4, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057e827, function_type: PhantomData};
}

// BFResourcePtr class functions
pub mod bfresourceptr {
    use super::*;

    pub const DELREF_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402e47, function_type: PhantomData};
    pub const DELREF_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402e5e, function_type: PhantomData};
    pub const DELREF_2: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402e6a, function_type: PhantomData};
    pub const DEALLOCATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402ec7, function_type: PhantomData};
    pub const DELREF_3: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402f76, function_type: PhantomData};
    pub const DELREF_4: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004038d9, function_type: PhantomData};
    pub const ALLOCATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004043f4, function_type: PhantomData};
    pub const DELREF_5: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040483c, function_type: PhantomData};
    pub const COPY_CTOR_0X406B44: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x00406b44, function_type: PhantomData};
    pub const ASSIGN_0X406B5D: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00406b5d, function_type: PhantomData};
    pub const DELREF_6: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00406b87, function_type: PhantomData};
    pub const COPY_CTOR_TAIL_0X406B93: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00406b93, function_type: PhantomData};
    pub const DELREF_7: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004072e3, function_type: PhantomData};
    pub const DELREF_8: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00407330, function_type: PhantomData};
    pub const DELREF_9: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00409b55, function_type: PhantomData};
    pub const DELREF_10: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040bcbd, function_type: PhantomData};
    pub const DELREF_11: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040c4bf, function_type: PhantomData};
    pub const VALID_0X40E327: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0040e327, function_type: PhantomData};
    pub const RESET_0X41E5FB: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x0041e5fb, function_type: PhantomData};
    pub const ASSIGN_0X41E604: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0041e604, function_type: PhantomData};
    pub const DELREF_12: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041e62e, function_type: PhantomData};
    pub const RELEASE_0X4AB9D9: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ab9d9, function_type: PhantomData};
    pub const RESET_0X4AB9E3: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004ab9e3, function_type: PhantomData};
    pub const ASSIGN_0X4AB9EC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004ab9ec, function_type: PhantomData};
    pub const DELREF_13: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004aba16, function_type: PhantomData};
    pub const RELEASE_TAIL_0X4ABA23: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004aba23, function_type: PhantomData};
    pub const RESET_0X4ABABC: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004ababc, function_type: PhantomData};
    pub const ASSIGN_0X4ABAC5: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004abac5, function_type: PhantomData};
    pub const DELREF_14: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004abaef, function_type: PhantomData};
    pub const RESET_0X4ABC5C: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004abc5c, function_type: PhantomData};
    pub const ASSIGN_0X4ABC65: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004abc65, function_type: PhantomData};
    pub const DELREF_15: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004abc8f, function_type: PhantomData};
    pub const RESET_0X4ABFE3: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004abfe3, function_type: PhantomData};
    pub const ASSIGN_0X4ABFEC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004abfec, function_type: PhantomData};
    pub const DELREF_16: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ac016, function_type: PhantomData};
    pub const RESET_0X4AC02D: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004ac02d, function_type: PhantomData};
    pub const ASSIGN_0X4AC036: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004ac036, function_type: PhantomData};
    pub const DELREF_17: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ac060, function_type: PhantomData};
    pub const DELREF_18: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ad053, function_type: PhantomData};
    pub const DELREF_19: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ad3bd, function_type: PhantomData};
    pub const RESET_0X4B3190: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004b3190, function_type: PhantomData};
    pub const ASSIGN_0X4B3199: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004b3199, function_type: PhantomData};
    pub const DELREF_20: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b31c3, function_type: PhantomData};
    pub const RESET_0X4C6722: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004c6722, function_type: PhantomData};
    pub const ASSIGN_0X4C672B: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004c672b, function_type: PhantomData};
    pub const DELREF_21: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6755, function_type: PhantomData};
    pub const RESET_0X4C6796: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004c6796, function_type: PhantomData};
    pub const ASSIGN_0X4C679F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004c679f, function_type: PhantomData};
    pub const DELREF_22: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c67c9, function_type: PhantomData};
    pub const DELREF_23: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00501628, function_type: PhantomData};
    pub const DELREF_24: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00503e66, function_type: PhantomData};
    pub const DELREF_25: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00503eb0, function_type: PhantomData};
    pub const DELREF_26: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00504054, function_type: PhantomData};
    pub const DELREF_27: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050409e, function_type: PhantomData};
    pub const DELREF_28: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005041ca, function_type: PhantomData};
    pub const DELREF_29: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00504214, function_type: PhantomData};
}

// BFResourceZip class functions
pub mod bfresourcezip {
    use super::*;

    pub const FIND_OFFSET: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> i32> = FunctionDef{address: 0x00403a1c, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00403b43, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, bool) -> u32> = FunctionDef{address: 0x004048da, function_type: PhantomData};
    pub const FIND_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i8, *const i8) -> *const i32> = FunctionDef{address: 0x004b9b73, function_type: PhantomData};
    pub const FIND_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8) -> *const i32> = FunctionDef{address: 0x004bf9fb, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00528ac1, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00528f94, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057e21f, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057e351, function_type: PhantomData};
    pub const INDEX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const i32> = FunctionDef{address: 0x00602f65, function_type: PhantomData};
}

// BFScenarioGoal class functions
pub mod bfscenariogoal {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> *const u32> = FunctionDef{address: 0x0061b9f6, function_type: PhantomData};
}

// BFScenarioMgr class functions
pub mod bfscenariomgr {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435a48, function_type: PhantomData};
    pub const GET_EXPANSION_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00453530, function_type: PhantomData};
    pub const GET_DEFAULT_EXPANSION_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00457816, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a6e2, function_type: PhantomData};
    pub const END_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0048a726, function_type: PhantomData};
    pub const GET_PICTURE_WIN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0048a922, function_type: PhantomData};
    pub const GET_STORY_WIN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0048a978, function_type: PhantomData};
    pub const RESUME_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004b27e8, function_type: PhantomData};
    pub const CLEAR_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b2a48, function_type: PhantomData};
    pub const ABORT_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b2a7f, function_type: PhantomData};
    pub const BEGIN_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x004c9bb2, function_type: PhantomData};
    pub const GET_NAME_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004cae17, function_type: PhantomData};
    pub const HAS_COMPLETED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x004cae6a, function_type: PhantomData};
    pub const GET_STORY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004f0497, function_type: PhantomData};
    pub const GET_NAME_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004fc83c, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504e6a, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052428d, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x005243e8, function_type: PhantomData};
    pub const LOAD_SCENARIO_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0058de19, function_type: PhantomData};
    pub const ADD_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0058e030, function_type: PhantomData};
    pub const PREPARE_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0058e33e, function_type: PhantomData};
    pub const IS_UNLOCKED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0058eb28, function_type: PhantomData};
    pub const LOAD_SCENARIO_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x0058eb71, function_type: PhantomData};
    pub const GET_PICTURE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0058eb9a, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0058f97d, function_type: PhantomData};
    pub const GET_EXPANSION_LOCKED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00592257, function_type: PhantomData};
    pub const GET_CROWD_AMBIENTS_NAME: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const u8> = FunctionDef{address: 0x00592632, function_type: PhantomData};
    pub const GET_WORLD_AMBIENTS_NAME: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const u8> = FunctionDef{address: 0x00592659, function_type: PhantomData};
    pub const GET_CROWD_CONFIG_NAME: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const u8> = FunctionDef{address: 0x00592680, function_type: PhantomData};
    pub const GET_WORLD_CONFIG_NAME: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const u8> = FunctionDef{address: 0x005926a7, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00600019, function_type: PhantomData};
    pub const GET_STORY_LOSE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00600037, function_type: PhantomData};
    pub const GET_PICTURE_LOSE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0060005e, function_type: PhantomData};
    pub const GET_STORY_LOCKED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00600085, function_type: PhantomData};
    pub const GET_PICTURE_LOCKED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x006000ac, function_type: PhantomData};
    pub const UNLOCK_ALL_SCENARIOS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x006000d3, function_type: PhantomData};
}

// BFScenarioMgr::BFScenarioInfo class functions
pub mod bfscenariomgr_bfscenarioinfo {
    use super::*;

    pub const BFSCENARIO_INFO_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00524947, function_type: PhantomData};
    pub const BFSCENARIO_INFO_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00524b54, function_type: PhantomData};
}

// BFScriptMgr class functions
pub mod bfscriptmgr {
    use super::*;

    pub const PARSE_FUNCTION: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const u32) -> bool> = FunctionDef{address: 0x00437d9b, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x0051df3f, function_type: PhantomData};
}

// BFSndMgr class functions
pub mod bfsndmgr {
    use super::*;

    pub const IS_ALT_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00406f7f, function_type: PhantomData};
    pub const GET_SCREEN_CENTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x0043f35f, function_type: PhantomData};
    pub const NEW_SOUND_GROUP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32, *const u32, *const u32, *const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004504a0, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005284a3, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d5e7, function_type: PhantomData};
    pub const DESTROY_SOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d870, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x005fed6a, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061feec, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x0061ff0a, function_type: PhantomData};
    pub const INSTANTIATE_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0061ff20, function_type: PhantomData};
}

// BFSoundMgr class functions
pub mod bfsoundmgr {
    use super::*;

    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x00527f39, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005fed4c, function_type: PhantomData};
}

// BFSubGoal class functions
pub mod bfsubgoal {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413a43, function_type: PhantomData};
    pub const GET_TARGET_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00431657, function_type: PhantomData};
    pub const GET_GOAL_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00431739, function_type: PhantomData};
    pub const GET_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043842f, function_type: PhantomData};
    pub const IS_VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00438436, function_type: PhantomData};
    pub const GET_GOAL_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0043844d, function_type: PhantomData};
    pub const SET_GOAL_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004708ea, function_type: PhantomData};
    pub const REACHED_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049933b, function_type: PhantomData};
    pub const HAS_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004993ae, function_type: PhantomData};
    pub const GET_GOAL_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x0049a06d, function_type: PhantomData};
    pub const SET_GOAL_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004a4954, function_type: PhantomData};
    pub const SET_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004a8b6f, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a8b7c, function_type: PhantomData};
    pub const CLEAR_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b248a, function_type: PhantomData};
    pub const SET_GOAL_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00604050, function_type: PhantomData};
    pub const SET_GOAL_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00604060, function_type: PhantomData};
    pub const GET_GOAL_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> *const IVec3> = FunctionDef{address: 0x00604070, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x006041a3, function_type: PhantomData};
}

// BFTerrainImage class functions
pub mod bfterrainimage {
    use super::*;

    pub const COMPUTE_IMAGE_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004aee5a, function_type: PhantomData};
}

// BFTerrainMgr class functions
pub mod bfterrainmgr {
    use super::*;

    pub const DESTRUCTOR_BODY_0X50475D: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050475d, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x005252ea, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052560a, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00602db1, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00602dcf, function_type: PhantomData};
}

// BFTerrainTypeInfo class functions
pub mod bfterraintypeinfo {
    use super::*;

    pub const GET_HELP_ID: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> u32> = FunctionDef{address: 0x004d9e0f, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "thiscall" fn(*const i32, i32) -> u32> = FunctionDef{address: 0x004da736, function_type: PhantomData};
    pub const BFTERRAIN_TYPE_INFO_0X4F26CB: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x004f26cb, function_type: PhantomData};
    pub const INITIALIZE: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const i8) -> *const i16> = FunctionDef{address: 0x00523c58, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const i32> = FunctionDef{address: 0x00523e33, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const i32, i32) -> *const i32> = FunctionDef{address: 0x005240b7, function_type: PhantomData};
}

// BFText class functions
pub mod bftext {
    use super::*;

    pub const LENGTH_IN_BYTES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00401523, function_type: PhantomData};
    pub const LENGTH_IN_CHARACTERS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00418ccf, function_type: PhantomData};
    pub const LENGTH_IN_CHARACTERS_TAIL_0X418CFD: FunctionDef<unsafe extern "fastcall" fn(*const u8)> = FunctionDef{address: 0x00418cfd, function_type: PhantomData};
    pub const CONVERT_TO_BYTES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x004ec1e3, function_type: PhantomData};
    pub const SUBSTR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i16, u32, u32) -> *const i16> = FunctionDef{address: 0x004ec280, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> *const i32> = FunctionDef{address: 0x006242b0, function_type: PhantomData};
}

// BFTile class functions
pub mod bftile {
    use super::*;

    pub const GET_LOCAL_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> i32> = FunctionDef{address: 0x0040f24d, function_type: PhantomData};
    pub const GET_LOCAL_ELEVATION_TAIL_0X40F4C8: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x0040f4c8, function_type: PhantomData};
    pub const GET_CORNER_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x0040f4f9, function_type: PhantomData};
    pub const GET_LOCAL_ELEVATION_TAIL_0X40F5D5: FunctionDef<unsafe extern "stdcall" fn(u32, u32, *const i32) -> i32> = FunctionDef{address: 0x0040f5d5, function_type: PhantomData};
    pub const IS_IN_ZOO: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8) -> u32> = FunctionDef{address: 0x0040fb8d, function_type: PhantomData};
    pub const ADD_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00410b0f, function_type: PhantomData};
    pub const REMOVE_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004121ed, function_type: PhantomData};
    pub const IS_GENTLY_SLOPED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00416504, function_type: PhantomData};
    pub const HAS_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x00427360, function_type: PhantomData};
    pub const IS_CLEAR_FOR_WALK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043f578, function_type: PhantomData};
    pub const IS_CLEAR_FOR_WALK_BY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004404d9, function_type: PhantomData};
    pub const VALIDATE_POSITIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x0044a0bf, function_type: PhantomData};
    pub const ADD_EDGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0044cd6d, function_type: PhantomData};
    pub const GET_MAX_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0045d8b5, function_type: PhantomData};
    pub const CAN_CHANGE_ELEVATION: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> bool> = FunctionDef{address: 0x0045d92d, function_type: PhantomData};
    pub const CAN_CHANGE_SHAPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0045e028, function_type: PhantomData};
    pub const SET_EDGE_FLAG: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, i32, u32, *const c_void)> = FunctionDef{address: 0x0045e1c2, function_type: PhantomData};
    pub const RAISE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool)> = FunctionDef{address: 0x0045e416, function_type: PhantomData};
    pub const LOWER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool)> = FunctionDef{address: 0x0045e70f, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00479975, function_type: PhantomData};
    pub const ADJUST_CORNER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, *const u32, i32) -> bool> = FunctionDef{address: 0x0048235a, function_type: PhantomData};
    pub const SET_CORNER_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, *const u32, i32) -> bool> = FunctionDef{address: 0x00482485, function_type: PhantomData};
    pub const HAS_SWIM_ONLY_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00489540, function_type: PhantomData};
    pub const GET_MIN_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00492d80, function_type: PhantomData};
    pub const SNAP_TO_EDGE: FunctionDef<unsafe extern "cdecl" fn(*const i32, u32) -> *const i32> = FunctionDef{address: 0x0049336d, function_type: PhantomData};
    pub const CALCULATE_SHAPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x004aea12, function_type: PhantomData};
    pub const EXPAND_VIRTUAL_SCREEN_REGION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004af0c3, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6964, function_type: PhantomData};
    pub const REMOVE_ALL_EDGES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6a17, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> bool> = FunctionDef{address: 0x004c864e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004c88ea, function_type: PhantomData};
    pub const ONLY_SWIMMING_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004de3f7, function_type: PhantomData};
    pub const HAS_SHARED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004e04ee, function_type: PhantomData};
    pub const REMOVE_EDGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x004f165b, function_type: PhantomData};
    pub const SET_EDGE_FLAG_0X4F16A3: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, i8, *const c_void)> = FunctionDef{address: 0x004f16a3, function_type: PhantomData};
    pub const SET_TERRAIN_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004f17e0, function_type: PhantomData};
    pub const ADD_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> u32> = FunctionDef{address: 0x004f402a, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32) -> u32> = FunctionDef{address: 0x004fe5c0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d169, function_type: PhantomData};
}

// BFTile::BFMap_tree class functions
pub mod bftile_bfmap_tree {
    use super::*;

    pub const BFMAP_TREE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> *const u32> = FunctionDef{address: 0x0046493e, function_type: PhantomData};
}

// BFUIMgr class functions
pub mod bfuimgr {
    use super::*;

    pub const GET_ELEMENT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0040157d, function_type: PhantomData};
    pub const SET_CONTROL_FORE_COLOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x0040ee08, function_type: PhantomData};
    pub const SET_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x00418e81, function_type: PhantomData};
    pub const HIDE_BUSY_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00418f2f, function_type: PhantomData};
    pub const SHOW_BUSY_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00418f43, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8) -> u32> = FunctionDef{address: 0x004193d8, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041a16b, function_type: PhantomData};
    pub const PREPARE_TO_HIDE_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0041ac35, function_type: PhantomData};
    pub const ADD_TIMER_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u8) -> u32> = FunctionDef{address: 0x0041acf5, function_type: PhantomData};
    pub const REMOVE_TIMER_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x0041ad6a, function_type: PhantomData};
    pub const DISPLAY_HELP_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool)> = FunctionDef{address: 0x0041b100, function_type: PhantomData};
    pub const HANDLE_MESSAGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32, u32) -> i32> = FunctionDef{address: 0x00441d7b, function_type: PhantomData};
    pub const GET_ELEMENT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> *const c_void> = FunctionDef{address: 0x0044232b, function_type: PhantomData};
    pub const GET_MAX_TOOLTIP_WIDTH: FunctionDef<unsafe extern "fastcall" fn(i32) -> u32> = FunctionDef{address: 0x00442d19, function_type: PhantomData};
    pub const FOCUS_CONTROL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0044316b, function_type: PhantomData};
    pub const CAPTURE_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00443560, function_type: PhantomData};
    pub const PLAY_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004436f6, function_type: PhantomData};
    pub const DESELECT_ELEMENT: FunctionDef<unsafe extern "stdcall" fn(i32)> = FunctionDef{address: 0x00443dd0, function_type: PhantomData};
    pub const ENABLE_ELEMENT: FunctionDef<unsafe extern "stdcall" fn(i32)> = FunctionDef{address: 0x00443e3e, function_type: PhantomData};
    pub const TRANSLATE_KEY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const i8> = FunctionDef{address: 0x0046bbd3, function_type: PhantomData};
    pub const DISPLAY_MESSAGE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, *const u32, *const u32, bool, bool)> = FunctionDef{address: 0x0049ccc3, function_type: PhantomData};
    pub const DISPLAY_MESSAGE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32, *const u32, *const u32, bool, bool)> = FunctionDef{address: 0x0049cec0, function_type: PhantomData};
    pub const SHOW_LAST_DIALOG: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a09cc, function_type: PhantomData};
    pub const HIDE_PERSISTENT_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004b28df, function_type: PhantomData};
    pub const DESTROY_CURSORS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b2caa, function_type: PhantomData};
    pub const CLEAR_MESSAGES: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004c6d10, function_type: PhantomData};
    pub const SELECT_ELEMENT: FunctionDef<unsafe extern "stdcall" fn(i32)> = FunctionDef{address: 0x004c7794, function_type: PhantomData};
    pub const INIT_CURSORS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d4118, function_type: PhantomData};
    pub const RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d41f4, function_type: PhantomData};
    pub const RELOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d594b, function_type: PhantomData};
    pub const RESET_ELEMENT_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d5bea, function_type: PhantomData};
    pub const SORT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d7b3c, function_type: PhantomData};
    pub const DISABLE_ELEMENT: FunctionDef<unsafe extern "stdcall" fn(i32)> = FunctionDef{address: 0x004df425, function_type: PhantomData};
    pub const REMOVE_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004e0965, function_type: PhantomData};
    pub const DELETE_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x004e0e21, function_type: PhantomData};
    pub const DISPLAY_HELP_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004fb613, function_type: PhantomData};
    pub const CONFIRM_DIALOG_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, i8, i8, i32) -> u32> = FunctionDef{address: 0x004ff63c, function_type: PhantomData};
    pub const CONFIRM_DIALOG_TAIL_0X4FF7DC: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32, u32, u32, u32, u8, u8) -> u32> = FunctionDef{address: 0x004ff7dc, function_type: PhantomData};
    pub const CONFIRM_DIALOG_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32, u32, *const i8, i8, i8, i32, i32) -> u32> = FunctionDef{address: 0x004fff2c, function_type: PhantomData};
    pub const DELETE_ALL_ELEMENTS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0050214c, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005021bb, function_type: PhantomData};
    pub const DELETE_ALL_ELEMENTS_1: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00502796, function_type: PhantomData};
    pub const RELEASE_SOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050342a, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00511054, function_type: PhantomData};
    pub const ADD_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00517cd3, function_type: PhantomData};
    pub const SET_BUILTIN_CALLBACK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00517d55, function_type: PhantomData};
    pub const ADD_ELEMENT_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00517d93, function_type: PhantomData};
    pub const SET_HELP_CONTROL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00519cc4, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0051dee9, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0051e3b8, function_type: PhantomData};
    pub const GET_SOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0051e972, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00539a66, function_type: PhantomData};
    pub const CONFIGURE_AND_SHOW_DIALOG: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const i8, bool) -> *const i16> = FunctionDef{address: 0x005a1b15, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00620515, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x006207b1, function_type: PhantomData};
}

// BFUnit class functions
pub mod bfunit {
    use super::*;

    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004102fc, function_type: PhantomData};
    pub const IS_SNAP_TO_GROUND: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00410309, function_type: PhantomData};
    pub const GET_NON_PATH_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004113d7, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00412cdc, function_type: PhantomData};
    pub const RESET_IDLE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00412d75, function_type: PhantomData};
    pub const GET_IDLE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x004133d6, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00413553, function_type: PhantomData};
    pub const SET_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16)> = FunctionDef{address: 0x00413754, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00413763, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x004137ae, function_type: PhantomData};
    pub const IS_SAME_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8> = FunctionDef{address: 0x00414530, function_type: PhantomData};
    pub const GET_PATH_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> u32> = FunctionDef{address: 0x0041456c, function_type: PhantomData};
    pub const GET_EDGE_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> i32> = FunctionDef{address: 0x004145da, function_type: PhantomData};
    pub const IS_MAX_COST_FOR_ALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004146d4, function_type: PhantomData};
    pub const CLIFFS_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00414798, function_type: PhantomData};
    pub const IDLE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00421eb7, function_type: PhantomData};
    pub const GO_TO_DEST_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i8) -> bool> = FunctionDef{address: 0x00422072, function_type: PhantomData};
    pub const GO_TO_DEST_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, u32) -> bool> = FunctionDef{address: 0x00422127, function_type: PhantomData};
    pub const GET_PATH_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> bool> = FunctionDef{address: 0x004221c3, function_type: PhantomData};
    pub const GET_PATH_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x00422238, function_type: PhantomData};
    pub const TILE_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x00423ac2, function_type: PhantomData};
    pub const IS_BLOCKED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> u32> = FunctionDef{address: 0x00423bc6, function_type: PhantomData};
    pub const FACE_TOWARD_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00426d1a, function_type: PhantomData};
    pub const FACE_TOWARD_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00426d4d, function_type: PhantomData};
    pub const STOP_EVERYTHING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool, bool)> = FunctionDef{address: 0x004275ef, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00427873, function_type: PhantomData};
    pub const GET_AIINFO_ON: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0043358f, function_type: PhantomData};
    pub const GET_EVENTS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32)> = FunctionDef{address: 0x00434a04, function_type: PhantomData};
    pub const UPDATE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435bbe, function_type: PhantomData};
    pub const UPDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435bf8, function_type: PhantomData};
    pub const GET_EVENTS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435cdb, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00435cf1, function_type: PhantomData};
    pub const RUN_BEHAVIOR_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00435cfb, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004360ee, function_type: PhantomData};
    pub const UPDATE_SUB_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00436161, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004362bf, function_type: PhantomData};
    pub const GET_DEST_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00436323, function_type: PhantomData};
    pub const SET_MOVE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00436586, function_type: PhantomData};
    pub const SET_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004365e0, function_type: PhantomData};
    pub const INTO_NEW_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00436815, function_type: PhantomData};
    pub const GET_MOVE_ANIM_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> *const i8> = FunctionDef{address: 0x00436c86, function_type: PhantomData};
    pub const REACHED_DESTINATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> bool> = FunctionDef{address: 0x0043a24b, function_type: PhantomData};
    pub const DO_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0043cb33, function_type: PhantomData};
    pub const SET_WORLD_DEST_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0043d25e, function_type: PhantomData};
    pub const SET_GRID_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0043d29a, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043dd1d, function_type: PhantomData};
    pub const SET_MOVING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8, i8)> = FunctionDef{address: 0x0043e5a5, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8, i8)> = FunctionDef{address: 0x0043e642, function_type: PhantomData};
    pub const CLEAR_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043e6c0, function_type: PhantomData};
    pub const CLEANUP_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043f4a0, function_type: PhantomData};
    pub const IS_NON_PATH_STEEP: FunctionDef<unsafe extern "stdcall" fn(i32) -> u32> = FunctionDef{address: 0x0044045e, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x004547cc, function_type: PhantomData};
    pub const CLEAR_STATE_VARIABLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046ad24, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00478252, function_type: PhantomData};
    pub const SET_WORLD_DEST_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0048bf55, function_type: PhantomData};
    pub const GET_MIN_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0048c2cc, function_type: PhantomData};
    pub const GET_MAX_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0048c2f7, function_type: PhantomData};
    pub const SET_HEIGHT_ABOVE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00492a51, function_type: PhantomData};
    pub const CHECK_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, *const u32, i32) -> bool> = FunctionDef{address: 0x00493e1c, function_type: PhantomData};
    pub const GET_NEXT_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const u32, u32)> = FunctionDef{address: 0x00499be7, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x004a354f, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a357b, function_type: PhantomData};
    pub const GET_FAST_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a52b0, function_type: PhantomData};
    pub const GET_FAST_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x004a52df, function_type: PhantomData};
    pub const SET_DEST_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004a7a90, function_type: PhantomData};
    pub const GO_TO_DEST_SUB_0X4A8C55: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i8) -> bool> = FunctionDef{address: 0x004a8c55, function_type: PhantomData};
    pub const GO_TO_DEST_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x004a8cfb, function_type: PhantomData};
    pub const GET_MOVE_ANIM_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a9871, function_type: PhantomData};
    pub const GET_MOVE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a9bb9, function_type: PhantomData};
    pub const RESET_MOVE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004a9cc1, function_type: PhantomData};
    pub const GET_MOVE_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x004a9e00, function_type: PhantomData};
    pub const SET_SELECTED: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004ee4a4, function_type: PhantomData};
    pub const INIT_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8)> = FunctionDef{address: 0x004f5465, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004f568c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004f59e7, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9c33, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0059518e, function_type: PhantomData};
    pub const SEND_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u8, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x0059def9, function_type: PhantomData};
    pub const FACE_AWAY_FROM_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005aa20b, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b241e, function_type: PhantomData};
    pub const GET_ICON_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x006021dc, function_type: PhantomData};
    pub const ABORT_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x006022b4, function_type: PhantomData};
    pub const CAN_IGNORE_BLOCKING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u8> = FunctionDef{address: 0x006022bf, function_type: PhantomData};
    pub const GOAL_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x006022c8, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x006022e9, function_type: PhantomData};
    pub const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> bool> = FunctionDef{address: 0x00602307, function_type: PhantomData};
    pub const GET_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0060238f, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x006023ac, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x00602481, function_type: PhantomData};
    pub const MORPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x00602929, function_type: PhantomData};
    pub const CHECK_DONE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00602a4a, function_type: PhantomData};
    pub const DECIDE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00602a77, function_type: PhantomData};
    pub const PICK_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00602ae2, function_type: PhantomData};
    pub const TELEPORT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x00602af2, function_type: PhantomData};
    pub const SHOW_GOAL_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i32, *const i32, i32, *const u32)> = FunctionDef{address: 0x00602b6a, function_type: PhantomData};
    pub const GET_HEIGHT_ABOVE_TERRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00602c74, function_type: PhantomData};
    pub const VF_RETURN0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> u8> = FunctionDef{address: 0x0061ff2f, function_type: PhantomData};
}

// BFUnitType class functions
pub mod bfunittype {
    use super::*;

    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004022e2, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00405bf9, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040fbd6, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00413792, function_type: PhantomData};
    pub const GET_SOUND_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x004309f7, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00460006, function_type: PhantomData};
    pub const GET_FAST_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a5294, function_type: PhantomData};
    pub const SET_IDLE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b551d, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b5de3, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32> = FunctionDef{address: 0x004b5faf, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x004be68c, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00500bda, function_type: PhantomData};
    pub const LOAD_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005ffd1a, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x005ffd1f, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005ffd3d, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005ffd43, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005ffe36, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005ffe58, function_type: PhantomData};
    pub const LOAD_ANIMATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005fff85, function_type: PhantomData};
    pub const LOAD_BSFUNCTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x005fff8a, function_type: PhantomData};
    pub const VALIDATE_AIFILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005fff9c, function_type: PhantomData};
}

// BFVersionInfo class functions
pub mod bfversioninfo {
    use super::*;

    pub const GET_VERSION_STRING: FunctionDef<unsafe extern "cdecl" fn(u32, *const c_void, u32) -> u32> = FunctionDef{address: 0x004bdfd4, function_type: PhantomData};
    pub const INIT_INSTANCE: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x005356ad, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057e0b3, function_type: PhantomData};
}

// BFWindow class functions
pub mod bfwindow {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d60a8, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x004d60ff, function_type: PhantomData};
    pub const RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x004d6141, function_type: PhantomData};
    pub const CENTER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d61db, function_type: PhantomData};
    pub const CHANGE_STYLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x004d62b3, function_type: PhantomData};
    pub const STYLE_POPUP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d641d, function_type: PhantomData};
    pub const STYLE_FIXED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052f150, function_type: PhantomData};
    pub const POINTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x005336d5, function_type: PhantomData};
    pub const ATTACH: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x00536486, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00587721, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005fd96a, function_type: PhantomData};
}

// BFWindowClass class functions
pub mod bfwindowclass {
    use super::*;

    pub const CREATE_WINDOW_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, i32)> = FunctionDef{address: 0x005362a4, function_type: PhantomData};
    pub const CREATE_WINDOW_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, i32, i32, i32, u32) -> u32> = FunctionDef{address: 0x005364ea, function_type: PhantomData};
    pub const MAKE_ICON: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32) -> bool> = FunctionDef{address: 0x005379c1, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x005379f6, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, u32) -> *const u32> = FunctionDef{address: 0x00578c6f, function_type: PhantomData};
    pub const UNREGISTER_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x00587672, function_type: PhantomData};
}

// BFWorldMgr class functions
pub mod bfworldmgr {
    use super::*;

    pub const ADD_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00410556, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i32> = FunctionDef{address: 0x00410d48, function_type: PhantomData};
    pub const GET_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool) -> i32> = FunctionDef{address: 0x0041176c, function_type: PhantomData};
    pub const GET_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00411797, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32> = FunctionDef{address: 0x0041e09e, function_type: PhantomData};
    pub const REMOVE_TRANSIENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32> = FunctionDef{address: 0x0041e221, function_type: PhantomData};
    pub const ADD_TRANSIENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x0043f2b5, function_type: PhantomData};
    pub const VERIFY_ENTITY_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8> = FunctionDef{address: 0x00443ffa, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0044f280, function_type: PhantomData};
    pub const INIT_UNLOCKED_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004533bc, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x00461047, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0046285b, function_type: PhantomData};
    pub const SORT_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00464ed9, function_type: PhantomData};
    pub const GET_DEFAULT_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x0046e532, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00477b4e, function_type: PhantomData};
    pub const FIND_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x004aa240, function_type: PhantomData};
    pub const ADD_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i32> = FunctionDef{address: 0x004be2bd, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6b18, function_type: PhantomData};
    pub const SET_MAP_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i8)> = FunctionDef{address: 0x004c85c0, function_type: PhantomData};
    pub const REMOVE_ALL_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050072b, function_type: PhantomData};
    pub const GET_ENTITY_REVERSE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool) -> u32> = FunctionDef{address: 0x00505348, function_type: PhantomData};
    pub const DESTRUCTOR_BODY_0X57D085: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057d085, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00593f2f, function_type: PhantomData};
    pub const UNLOCK_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00598cdc, function_type: PhantomData};
    pub const REMOVE_ALL_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005b1149, function_type: PhantomData};
    pub const VERIFY_ENTITY_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b66c4, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x005fe9b2, function_type: PhantomData};
}

// CQuantizer class functions
pub mod cquantizer {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> *const u32> = FunctionDef{address: 0x004addb1, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004adebe, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061f8a2, function_type: PhantomData};
}

// DSMoviePlayer class functions
pub mod dsmovieplayer {
    use super::*;

    pub const SCALAR_DELETING_DESTRUCTOR_0X52ADD5: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0052add5, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052adf3, function_type: PhantomData};
    pub const RELEASE_INTERFACES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052c3d7, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052c59e, function_type: PhantomData};
}

// DX8SndMgr class functions
pub mod dx8sndmgr {
    use super::*;

    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004070b0, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> u32> = FunctionDef{address: 0x004070cf, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00407369, function_type: PhantomData};
    pub const ADD_TO_PLAYING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041c922, function_type: PhantomData};
    pub const IS_IN_PLAY_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041e32a, function_type: PhantomData};
    pub const IS_IN_PLAY_LIST_0X41E337: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u8> = FunctionDef{address: 0x0041e337, function_type: PhantomData};
    pub const REMOVE_FROM_PLAYING_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0041e566, function_type: PhantomData};
    pub const UPDATE_PLAYING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004352ac, function_type: PhantomData};
    pub const REMOVE_FROM_PLAYING_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004fbe42, function_type: PhantomData};
    pub const PAUSE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ffc00, function_type: PhantomData};
    pub const UN_PAUSE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ffcc1, function_type: PhantomData};
    pub const CREATE_DIRECT_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00527751, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005277c2, function_type: PhantomData};
    pub const SET_PRIMARY_BUFFER_FORMAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00527bf9, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d761, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057dad3, function_type: PhantomData};
    pub const UPDATE_PLAYING_VOLUMES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058b922, function_type: PhantomData};
    pub const INSTANTIATE_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0061fed4, function_type: PhantomData};
}

// DX8Sound class functions
pub mod dx8sound {
    use super::*;

    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004029d5, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> u32> = FunctionDef{address: 0x00406f83, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00407010, function_type: PhantomData};
    pub const NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00407374, function_type: PhantomData};
    pub const IS_PLAYING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0040747c, function_type: PhantomData};
    pub const IS_PLAYING_TAIL_0X4074A1: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x004074a1, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004074d3, function_type: PhantomData};
    pub const SET_BASE_ATTENUATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00407523, function_type: PhantomData};
    pub const SET_FADE_ATTENUATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00407555, function_type: PhantomData};
    pub const SET_VOLUME: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0040757b, function_type: PhantomData};
    pub const BRING_ALIVE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c488, function_type: PhantomData};
    pub const GET_SOUND_RESOURCE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c514, function_type: PhantomData};
    pub const INSTANTIATE_INNER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x0041c5a4, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041c77c, function_type: PhantomData};
    pub const IS_IN_PLAY_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041e31e, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041e3a1, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x0041e3da, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041ed99, function_type: PhantomData};
    pub const PLAY_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00440764, function_type: PhantomData};
    pub const PLAY_TAIL_0X4407FF: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004407ff, function_type: PhantomData};
    pub const UPDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0044153b, function_type: PhantomData};
    pub const PLAY_LOOPED_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00441797, function_type: PhantomData};
    pub const PLAY_LOOPED_TAIL_0X441834: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00441834, function_type: PhantomData};
    pub const PLAY_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044369a, function_type: PhantomData};
    pub const PLAY_LOOPED_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fc592, function_type: PhantomData};
    pub const HUSH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ffc6b, function_type: PhantomData};
    pub const GET_VOLUME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x004ffc9f, function_type: PhantomData};
    pub const UN_HUSH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ffd3a, function_type: PhantomData};
    pub const MGR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057d5e1, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8)> = FunctionDef{address: 0x0061fd37, function_type: PhantomData};
    pub const PLAY_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0061fd4c, function_type: PhantomData};
    pub const PLAY_LOOPED_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0061fe0e, function_type: PhantomData};
}

// GXCanvas class functions
pub mod gxcanvas {
    use super::*;

    pub const GET_DC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x004014c8, function_type: PhantomData};
    pub const RELEASE_DC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004014f5, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004050f7, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> u32> = FunctionDef{address: 0x00405792, function_type: PhantomData};
    pub const GET_PIXEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x0040710e, function_type: PhantomData};
    pub const SET_COLOR_KEY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x004071cd, function_type: PhantomData};
    pub const IS_COLOR_KEY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00416cea, function_type: PhantomData};
    pub const DRAW_CLIPPED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x0041981c, function_type: PhantomData};
    pub const TO_RGBA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x004acd02, function_type: PhantomData};
    pub const STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32, i32, i32) -> u32> = FunctionDef{address: 0x004b189d, function_type: PhantomData};
    pub const LOCK_WRITE_0X5FFA2F: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005ffa2f, function_type: PhantomData};
}

// GXDynamicLLE class functions
pub mod gxdynamiclle {
    use super::*;

    pub const CLEAR: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004abfd6, function_type: PhantomData};
    pub const CLEAR_TAIL_0X4AC023: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ac023, function_type: PhantomData};
    pub const CLEAR_TAIL_0X4AC06D: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ac06d, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, *const u8) -> bool> = FunctionDef{address: 0x004aca7f, function_type: PhantomData};
    pub const BUILD: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, *const u8, *const c_void, *const i8, i8)> = FunctionDef{address: 0x004acdda, function_type: PhantomData};
    pub const BUILD_TAIL_0X4AD060: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u32, u8, u32) -> u32> = FunctionDef{address: 0x004ad060, function_type: PhantomData};
}

// GXGraphicsMgr class functions
pub mod gxgraphicsmgr {
    use super::*;

    pub const LOAD_PALETTE_MAP: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> i32> = FunctionDef{address: 0x00403600, function_type: PhantomData};
    pub const CREATE_UISURFACE_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32) -> *const u32> = FunctionDef{address: 0x0041b98c, function_type: PhantomData};
    pub const CREATE_UISURFACE_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u32) -> u32> = FunctionDef{address: 0x0041ba54, function_type: PhantomData};
    pub const COPY_PALETTE_MAP: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> i32> = FunctionDef{address: 0x004abcac, function_type: PhantomData};
    pub const TOGGLE_FULLSCREEN: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x004d5fc6, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8, i32, i32, i32, i8) -> u32> = FunctionDef{address: 0x004d6c59, function_type: PhantomData};
    pub const INITIALIZE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, u32)> = FunctionDef{address: 0x00533e4b, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "fastcall" fn(u32) -> bool> = FunctionDef{address: 0x00533fe6, function_type: PhantomData};
    pub const DESTROY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057de67, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0057de8e, function_type: PhantomData};
}

// GXImage class functions
pub mod gximage {
    use super::*;

    pub const DRAW_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, u32) -> u32> = FunctionDef{address: 0x0040d8bf, function_type: PhantomData};
    pub const GXIMAGE_0X40D8EC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0040d8ec, function_type: PhantomData};
    pub const GXIMAGE_TAIL_0X40D927: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0040d927, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0040d94b, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x004b3223, function_type: PhantomData};
    pub const X_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b3297, function_type: PhantomData};
    pub const X_SIZE_0X4B3534: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b3534, function_type: PhantomData};
    pub const Y_SIZE_0X4B3551: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b3551, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b3685, function_type: PhantomData};
    pub const GXIMAGE_0X500B5B: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00500b5b, function_type: PhantomData};
    pub const GXIMAGE_0X501098: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00501098, function_type: PhantomData};
    pub const Y_SIZE_0X522887: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00522887, function_type: PhantomData};
    pub const X_SIZE_0X5228A3: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005228a3, function_type: PhantomData};
    pub const GXIMAGE_0X522984: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00522984, function_type: PhantomData};
    pub const GXIMAGE_TAIL_0X5229BF: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005229bf, function_type: PhantomData};
    pub const Y_SIZE_0X5232FA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005232fa, function_type: PhantomData};
    pub const X_SIZE_0X523316: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00523316, function_type: PhantomData};
    pub const GXIMAGE_0X523445: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00523445, function_type: PhantomData};
    pub const GXIMAGE_TAIL_0X523480: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00523480, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061ef74, function_type: PhantomData};
    pub const NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061efa1, function_type: PhantomData};
    pub const IMAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x0061efb0, function_type: PhantomData};
    pub const DESTRUCTOR_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061f0aa, function_type: PhantomData};
    pub const DRAW_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, u32) -> u32> = FunctionDef{address: 0x0061f0c8, function_type: PhantomData};
}

// GXImageBMP class functions
pub mod gximagebmp {
    use super::*;

    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x004b3216, function_type: PhantomData};
    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6714, function_type: PhantomData};
    pub const RELEASE_TAIL_0X4C6762: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c6762, function_type: PhantomData};
    pub const GXIMAGE_BMP_TAIL_0X4C67D6: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c67d6, function_type: PhantomData};
    pub const GXIMAGE_BMP_TAIL_0X4C67E6: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c67e6, function_type: PhantomData};
    pub const DRAW_TAIL_0X4F2826: FunctionDef<unsafe extern "fastcall" fn(*const u8, *const u8)> = FunctionDef{address: 0x004f2826, function_type: PhantomData};
    pub const DRAW_TAIL_0X4F2832: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f2832, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005234c0, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x005234da, function_type: PhantomData};
    pub const BIT_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x005235d0, function_type: PhantomData};
    pub const Y_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005235e2, function_type: PhantomData};
    pub const X_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005235f1, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, u32) -> u32> = FunctionDef{address: 0x00523830, function_type: PhantomData};
    pub const DRAW_TAIL_0X523AE4: FunctionDef<unsafe extern "fastcall" fn(*const u8, *const u8) -> u32> = FunctionDef{address: 0x00523ae4, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00523b64, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061f3b0, function_type: PhantomData};
    pub const NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061f3dc, function_type: PhantomData};
    pub const IMAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0061f3ea, function_type: PhantomData};
}

// GXImageBase class functions
pub mod gximagebase {
    use super::*;

    pub const GXIMAGE_BASE_0X40D920: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0040d920, function_type: PhantomData};
    pub const GXIMAGE_BASE_0X4B31D9: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b31d9, function_type: PhantomData};
    pub const GXIMAGE_BASE_TAIL_0X4B31E0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b31e0, function_type: PhantomData};
    pub const GXIMAGE_BASE_0X5010CC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005010cc, function_type: PhantomData};
}

// GXImageTGA class functions
pub mod gximagetga {
    use super::*;

    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, u32) -> u32> = FunctionDef{address: 0x004b2db2, function_type: PhantomData};
    pub const DRAW_TAIL_0X4B305F: FunctionDef<unsafe extern "fastcall" fn(*const u8, *const u32, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x004b305f, function_type: PhantomData};
    pub const DESTRUCTOR_BODY_0X4B3178: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b3178, function_type: PhantomData};
    pub const GXIMAGE_TGA_TAIL_0X4B31D0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b31d0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004b31e2, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x004b32a7, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b33ba, function_type: PhantomData};
    pub const BIT_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004b33d3, function_type: PhantomData};
    pub const Y_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x004b33de, function_type: PhantomData};
    pub const X_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u16> = FunctionDef{address: 0x004b33ec, function_type: PhantomData};
    pub const IMAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0061f8ce, function_type: PhantomData};
}

// GXLLE class functions
pub mod gxlle {
    use super::*;

    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, bool, i32, *const u8) -> bool> = FunctionDef{address: 0x00432710, function_type: PhantomData};
    pub const GET_PIXEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, bool, i32, u32) -> u32> = FunctionDef{address: 0x00432ae5, function_type: PhantomData};
    pub const DRAW_BLENDED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, bool, i32, f32) -> bool> = FunctionDef{address: 0x0043415b, function_type: PhantomData};
    pub const DRAW_MONOLITH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, bool, i32) -> bool> = FunctionDef{address: 0x0047c948, function_type: PhantomData};
    pub const DRAW_LOCKED_D24ZI_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, i32, u32) -> u32> = FunctionDef{address: 0x00480a28, function_type: PhantomData};
    pub const DRAW_LOCKED_D24ZI_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, i32, u32) -> u32> = FunctionDef{address: 0x00480c88, function_type: PhantomData};
    pub const DRAW_LOCKED_D32ZI_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, u32, i32) -> u32> = FunctionDef{address: 0x0048d7aa, function_type: PhantomData};
    pub const DRAW_LOCKED_D32ZI_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, u32, i32) -> u32> = FunctionDef{address: 0x0048d9c2, function_type: PhantomData};
    pub const COMPRESS: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32, u32, u32, *const c_void, *const i8, *const u8, u32) -> *const u32> = FunctionDef{address: 0x004ad3d6, function_type: PhantomData};
    pub const DRAW_LOCKED_D16ZI_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004d725a, function_type: PhantomData};
    pub const DRAW_LOCKED_D16ZI_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004d7468, function_type: PhantomData};
    pub const DRAW_LOCKED_D32ZO_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004ee8a7, function_type: PhantomData};
    pub const DRAW_LOCKED_D32ZO_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004eeb8b, function_type: PhantomData};
    pub const DRAW_LOCKED_D16ZN_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004f47aa, function_type: PhantomData};
    pub const DRAW_LOCKED_D16ZN_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004f493b, function_type: PhantomData};
    pub const DRAW_DITHER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, bool, i32, *const u8) -> bool> = FunctionDef{address: 0x004faecf, function_type: PhantomData};
    pub const DRAW_DITHER_FAST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, bool, i32, *const u8)> = FunctionDef{address: 0x004faf83, function_type: PhantomData};
    pub const DRAW_LOCKED_D32ZN_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32) -> bool> = FunctionDef{address: 0x004fe96e, function_type: PhantomData};
    pub const DRAW_LOCKED_D32ZN_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32) -> bool> = FunctionDef{address: 0x004febe9, function_type: PhantomData};
    pub const DRAW_BLENDED50PCT32BIT_NO_ZOOM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, bool) -> bool> = FunctionDef{address: 0x004ff10d, function_type: PhantomData};
    pub const DRAW_DITHER_NO_ZOOM_NO_FLIP32: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void, i32, i32, *const u8) -> bool> = FunctionDef{address: 0x004ff406, function_type: PhantomData};
    pub const DRAW_LOCKED_D16ZO_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x00505d5e, function_type: PhantomData};
    pub const DRAW_LOCKED_D16ZO_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x00505fed, function_type: PhantomData};
    pub const DRAW_LOCKED_D24ZO_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x0052e544, function_type: PhantomData};
    pub const DRAW_LOCKED_D24ZO_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x0052e881, function_type: PhantomData};
    pub const DRAW_LOCKED_D24ZN_F0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x005b1695, function_type: PhantomData};
    pub const DRAW_LOCKED_D24ZN_F1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x005b1991, function_type: PhantomData};
}

// GXLLEAnim class functions
pub mod gxlleanim {
    use super::*;

    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402f13, function_type: PhantomData};
    pub const RELEASE_TAIL_0X402F83: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00402f83, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0040bbc1, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040bc77, function_type: PhantomData};
    pub const GXLLEANIM_TAIL_0X40BCCA: FunctionDef<unsafe extern "stdcall" fn(u32)> = FunctionDef{address: 0x0040bcca, function_type: PhantomData};
    pub const COPY_CTOR_0X40C429: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0040c429, function_type: PhantomData};
    pub const COPY_CTOR_TAIL_0X40C4CB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0040c4cb, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00411e21, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x00411eb8, function_type: PhantomData};
    pub const LOAD_FULL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x00411f02, function_type: PhantomData};
    pub const DESTRUCTOR_0X5FFCC6: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x005ffcc6, function_type: PhantomData};
    pub const SCALAR_DELETING_DESTRUCTOR_0X60E4F5: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0060e4f5, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0061cbd3, function_type: PhantomData};
    pub const COPY_CTOR: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x0061ce6c, function_type: PhantomData};
}

// GXLLEAnimSet class functions
pub mod gxlleanimset {
    use super::*;

    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004069d0, function_type: PhantomData};
    pub const ATTEMPT_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8) -> bool> = FunctionDef{address: 0x00406a22, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00406b0e, function_type: PhantomData};
    pub const ATTEMPT_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const i8) -> bool> = FunctionDef{address: 0x0040b967, function_type: PhantomData};
    pub const DATA_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x0040bf92, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8)> = FunctionDef{address: 0x004bddbc, function_type: PhantomData};
    pub const RELEASE_TAIL_0X501635: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u32)> = FunctionDef{address: 0x00501635, function_type: PhantomData};
}

// GXMixer class functions
pub mod gxmixer {
    use super::*;

    pub const GET_ANIM_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004010e7, function_type: PhantomData};
    pub const SET_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u8)> = FunctionDef{address: 0x0040165f, function_type: PhantomData};
    pub const ADVANCE_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004074de, function_type: PhantomData};
    pub const SET_PLAYING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x0040dd08, function_type: PhantomData};
    pub const SET_BASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i8)> = FunctionDef{address: 0x0040de33, function_type: PhantomData};
    pub const TOTAL_CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040df80, function_type: PhantomData};
    pub const SET_BASE_TAIL_0X40E0FC: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8)> = FunctionDef{address: 0x0040e0fc, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8)> = FunctionDef{address: 0x0040e214, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0040e420, function_type: PhantomData};
    pub const GET_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const c_void> = FunctionDef{address: 0x00411fed, function_type: PhantomData};
    pub const GET_TOTAL_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00412096, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x004187a6, function_type: PhantomData};
    pub const GET_MSPF: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> u32> = FunctionDef{address: 0x0041eb1b, function_type: PhantomData};
    pub const GET_NUM_FRAMES: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> i32> = FunctionDef{address: 0x0041eb57, function_type: PhantomData};
    pub const ADVANCE_SET_TAIL_0X422B13: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00422b13, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u8)> = FunctionDef{address: 0x004325a9, function_type: PhantomData};
    pub const GET_LLE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const c_void> = FunctionDef{address: 0x004329f0, function_type: PhantomData};
    pub const SET_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8)> = FunctionDef{address: 0x004340e1, function_type: PhantomData};
    pub const GET_CURRENT_FRAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043fd53, function_type: PhantomData};
    pub const GET_CURRENT_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043fd9a, function_type: PhantomData};
    pub const CLEAR_ALL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b1e62, function_type: PhantomData};
    pub const DRAW_BLENDED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, f32)> = FunctionDef{address: 0x0061cf06, function_type: PhantomData};
}

// GXMixerLink class functions
pub mod gxmixerlink {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004016c7, function_type: PhantomData};
    pub const OPERATOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const u32> = FunctionDef{address: 0x00401718, function_type: PhantomData};
    pub const SCALAR_DELETING_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u8) -> *const i32> = FunctionDef{address: 0x00404f42, function_type: PhantomData};
    pub const COPY_0X40DDD5: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32)> = FunctionDef{address: 0x0040ddd5, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, u8, i32) -> *const u32> = FunctionDef{address: 0x0040de05, function_type: PhantomData};
    pub const DURATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x0042514c, function_type: PhantomData};
    pub const COPY_0X43F537: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32)> = FunctionDef{address: 0x0043f537, function_type: PhantomData};
    pub const DESTRUCTOR_0X4A0655: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004a0655, function_type: PhantomData};
}

// GXPalette class functions
pub mod gxpalette {
    use super::*;

    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> u32> = FunctionDef{address: 0x004abb26, function_type: PhantomData};
    pub const FIND_NEAREST_COLOR_INDEX: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, u32, u32) -> u32> = FunctionDef{address: 0x004ad794, function_type: PhantomData};
}

// GXPaletteMap class functions
pub mod gxpalettemap {
    use super::*;

    pub const COPY_COLORS: FunctionDef<unsafe extern "stdcall" fn(u32)> = FunctionDef{address: 0x00433f66, function_type: PhantomData};
    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004ab9b0, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8)> = FunctionDef{address: 0x004aba2d, function_type: PhantomData};
    pub const ATTEMPT_TAIL_0X4ABAFC: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x004abafc, function_type: PhantomData};
    pub const SET_PIXEL_FORMAT_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8)> = FunctionDef{address: 0x004abb05, function_type: PhantomData};
    pub const SET_PIXEL_FORMAT_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32)> = FunctionDef{address: 0x004abb84, function_type: PhantomData};
    pub const RESET_ALL_COLORS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32)> = FunctionDef{address: 0x004abb94, function_type: PhantomData};
    pub const ATTEMPT_TAIL_0X4ABC9C: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x004abc9c, function_type: PhantomData};
    pub const CREATE_NEW_COLORS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32)> = FunctionDef{address: 0x004ebcbf, function_type: PhantomData};
}

// GXPixelFormat class functions
pub mod gxpixelformat {
    use super::*;

    pub const PACK_COLOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> u64> = FunctionDef{address: 0x004902f5, function_type: PhantomData};
}

// GXVideoManager class functions
pub mod gxvideomanager {
    use super::*;

    pub const FLIP: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> bool> = FunctionDef{address: 0x004013bf, function_type: PhantomData};
    pub const CREATE_SURFACE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u32, u32) -> *const c_void> = FunctionDef{address: 0x0041ba74, function_type: PhantomData};
    pub const FLIP_TO_GDI: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x004cc682, function_type: PhantomData};
    pub const SWITCH_MODE: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004d601e, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8, i32, i32, i32, i8) -> u32> = FunctionDef{address: 0x004d64ab, function_type: PhantomData};
    pub const RELEASE_SURFACES: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004d67a2, function_type: PhantomData};
    pub const SETUP_FULLSCREEN: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8) -> u32> = FunctionDef{address: 0x004d6894, function_type: PhantomData};
    pub const CREATE_FLIPPING_CHAIN: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> u32> = FunctionDef{address: 0x004d6ae1, function_type: PhantomData};
    pub const SETUP_WINDOWED: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8) -> u32> = FunctionDef{address: 0x0052f1d0, function_type: PhantomData};
    pub const CREATE_BLT_SURFACES: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> u32> = FunctionDef{address: 0x0052f2a6, function_type: PhantomData};
    pub const CREATE_DIRECT_DRAW: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> u32> = FunctionDef{address: 0x00533d0a, function_type: PhantomData};
    pub const INITIALIZE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, u32) -> u32> = FunctionDef{address: 0x00533db5, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x0053407d, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0057df69, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0057dfc7, function_type: PhantomData};
    pub const RELEASE_DIRECT_DRAW: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0057e01e, function_type: PhantomData};
}

// HTTPCallbackInterface class functions
pub mod httpcallbackinterface {
    use super::*;

    pub const CHECK_COMPLETED: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> u8> = FunctionDef{address: 0x0059f93f, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32) -> *const i32> = FunctionDef{address: 0x00626afd, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const i32> = FunctionDef{address: 0x00626b1d, function_type: PhantomData};
    pub const NOTIFY_DONE: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x00626b35, function_type: PhantomData};
    pub const NOTIFY_ERROR: FunctionDef<unsafe extern "thiscall" fn(*const i32, i32, i32)> = FunctionDef{address: 0x00626b3e, function_type: PhantomData};
    pub const CHECK_ERROR: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> u32> = FunctionDef{address: 0x00626b4f, function_type: PhantomData};
}

// HTTPUtil class functions
pub mod httputil {
    use super::*;

    pub const PARSE_URL: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, u32, *const u32, i32, *const u8, u32, *const u32)> = FunctionDef{address: 0x00627585, function_type: PhantomData};
    pub const INIT_SOCKET: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i16, *const i8) -> u32> = FunctionDef{address: 0x00627699, function_type: PhantomData};
    pub const SEND_STRING: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, *const i8) -> u32> = FunctionDef{address: 0x00627775, function_type: PhantomData};
    pub const GET_HTTPMEMORY: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, u32, u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x006277ea, function_type: PhantomData};
    pub const GET_HTTPFILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, u32, u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00627a17, function_type: PhantomData};
    pub const RE_GET_FILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00627c0c, function_type: PhantomData};
    pub const SEND_HTTPGET: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u32) -> u32> = FunctionDef{address: 0x00627c5d, function_type: PhantomData};
    pub const READ_HTTPTO_MEMORY: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, u32, *const i32) -> *const i16> = FunctionDef{address: 0x00627cc4, function_type: PhantomData};
    pub const READ_HTTPTO_FILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8, u32, u32) -> u32> = FunctionDef{address: 0x00627ef2, function_type: PhantomData};
}

// IScroller class functions
pub mod iscroller {
    use super::*;

    pub const INIT_SB: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, *const i32)> = FunctionDef{address: 0x004d4971, function_type: PhantomData};
    pub const LOAD_SB: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void, *const u8) -> bool> = FunctionDef{address: 0x00510ba2, function_type: PhantomData};
}

// PoolAlloc class functions
pub mod poolalloc {
    use super::*;

    pub const ALLOCATE: FunctionDef<unsafe extern "cdecl" fn(u32) -> *const c_void> = FunctionDef{address: 0x0040107f, function_type: PhantomData};
    pub const DEALLOCATE_N_4: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x004012f3, function_type: PhantomData};
    pub const DEALLOCATE_NULLABLE: FunctionDef<unsafe extern "stdcall" fn(*const u32, u32)> = FunctionDef{address: 0x00401a2f, function_type: PhantomData};
    pub const DEALLOCATE: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32)> = FunctionDef{address: 0x00401b16, function_type: PhantomData};
    pub const DEALLOCATE_N_24: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x004023c6, function_type: PhantomData};
    pub const DEALLOCATE_N_20: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00402891, function_type: PhantomData};
    pub const REFILL: FunctionDef<unsafe extern "cdecl" fn(i32) -> *const c_void> = FunctionDef{address: 0x00402f85, function_type: PhantomData};
    pub const CHUNK_ALLOC: FunctionDef<unsafe extern "cdecl" fn(u32, *const u32) -> *const u32> = FunctionDef{address: 0x0040355a, function_type: PhantomData};
    pub const DEALLOCATE_N_12: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00404f0c, function_type: PhantomData};
    pub const DEALLOCATE_N_8: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00417436, function_type: PhantomData};
    pub const DEALLOCATE_N_44: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x004174a4, function_type: PhantomData};
    pub const DEALLOCATE_N_28: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x004f2629, function_type: PhantomData};
    pub const DEALLOCATE_N_48: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00504730, function_type: PhantomData};
    pub const DEALLOCATE_N_52: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00513adb, function_type: PhantomData};
    pub const ALLOCATE_0X52A2D6: FunctionDef<unsafe extern "stdcall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052a2d6, function_type: PhantomData};
}

// SNDSound class functions
pub mod sndsound {
    use super::*;

    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402876, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00405ec9, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x00407033, function_type: PhantomData};
    pub const IS_IN_PLAY_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004070fe, function_type: PhantomData};
    pub const IS_PLAYING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004074a5, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004074b5, function_type: PhantomData};
    pub const SET_BASE_ATTENUATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0040752d, function_type: PhantomData};
    pub const SET_FADE_ATTENUATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00407541, function_type: PhantomData};
    pub const SET_VOLUME: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004075ca, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> u32> = FunctionDef{address: 0x00411585, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041eda7, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041edd1, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0041ee06, function_type: PhantomData};
    pub const PLAY_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00440750, function_type: PhantomData};
    pub const UPDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00441527, function_type: PhantomData};
    pub const PLAY_LOOPED_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00441783, function_type: PhantomData};
    pub const PLAY_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004436e6, function_type: PhantomData};
    pub const ACQUIRE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8)> = FunctionDef{address: 0x00460ffe, function_type: PhantomData};
    pub const NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b3287, function_type: PhantomData};
    pub const PLAY_LOOPED_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fc607, function_type: PhantomData};
    pub const MGR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061ef92, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0061fccd, function_type: PhantomData};
    pub const PLAY_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0061fce6, function_type: PhantomData};
    pub const PLAY_LOOPED_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0061fcfa, function_type: PhantomData};
    pub const GET_VOLUME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061fd0e, function_type: PhantomData};
    pub const HUSH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061fd1d, function_type: PhantomData};
    pub const UN_HUSH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061fd2a, function_type: PhantomData};
}

// SNDSoundBase class functions
pub mod sndsoundbase {
    use super::*;

    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041e39a, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061fc9c, function_type: PhantomData};
    pub const HUSH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061fcba, function_type: PhantomData};
    pub const UN_HUSH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061fcc5, function_type: PhantomData};
}

// SNDSoundResource class functions
pub mod sndsoundresource {
    use super::*;

    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004072fa, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041c571, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041e5e3, function_type: PhantomData};
    pub const SNDSOUND_RESOURCE_TAIL_0X41E63B: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0041e63b, function_type: PhantomData};
    pub const NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061f8c0, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061ff34, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x0061ff52, function_type: PhantomData};
    pub const PREPARE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> u32> = FunctionDef{address: 0x0061ffaf, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0062000b, function_type: PhantomData};
    pub const SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00620029, function_type: PhantomData};
    pub const GET_CB_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00620037, function_type: PhantomData};
    pub const GET_AVG_BYTES_PER_SEC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0062005d, function_type: PhantomData};
    pub const GET_BLOCK_ALIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00620082, function_type: PhantomData};
    pub const GET_NUM_CHANNELS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x006200a8, function_type: PhantomData};
    pub const GET_SAMPLE_RATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x006200ce, function_type: PhantomData};
    pub const GET_BITS_PER_SAMPLE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x006200f3, function_type: PhantomData};
    pub const GET_FORMAT_TAG: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00620119, function_type: PhantomData};
    pub const DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00620142, function_type: PhantomData};
}

// SNDSoundResourceWAV class functions
pub mod sndsoundresourcewav {
    use super::*;

    pub const RELEASE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004072a3, function_type: PhantomData};
    pub const RELEASE_INNER: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004072f0, function_type: PhantomData};
    pub const VALID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0040733d, function_type: PhantomData};
    pub const DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00407378, function_type: PhantomData};
    pub const ATTEMPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x0041c4c2, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041c58a, function_type: PhantomData};
    pub const SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0041c789, function_type: PhantomData};
    pub const GET_BITS_PER_SAMPLE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c79b, function_type: PhantomData};
    pub const GET_FORMAT_TAG: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c7a3, function_type: PhantomData};
    pub const GET_CB_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c7ab, function_type: PhantomData};
    pub const GET_AVG_BYTES_PER_SEC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c7b3, function_type: PhantomData};
    pub const GET_BLOCK_ALIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c7ba, function_type: PhantomData};
    pub const GET_NUM_CHANNELS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c7c2, function_type: PhantomData};
    pub const GET_SAMPLE_RATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041c7ca, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0041e5c5, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041e63d, function_type: PhantomData};
}

// Sorter class functions
pub mod sorter {
    use super::*;

    pub const INSERT_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, i8, *const i32)> = FunctionDef{address: 0x00431c3e, function_type: PhantomData};
    pub const POINT_IN_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004333c2, function_type: PhantomData};
    pub const REPRODUCE_STORED_DRAWING_ORDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004342ac, function_type: PhantomData};
    pub const SET_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0044afe0, function_type: PhantomData};
    pub const INIT_TILE_RANDOMS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044b703, function_type: PhantomData};
    pub const SET_MAP_TAIL_0X44B76B: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u8, u8, u32, u8, u32, u32, u32, u32)> = FunctionDef{address: 0x0044b76b, function_type: PhantomData};
    pub const ACQUIRE_ANIS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00461609, function_type: PhantomData};
    pub const INSERT_MAP_TAIL_0X49115C: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u32, u8, u8, u8, u8, u8, u8)> = FunctionDef{address: 0x0049115c, function_type: PhantomData};
    pub const DRAW_TANK1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32)> = FunctionDef{address: 0x004cd3a8, function_type: PhantomData};
    pub const RELEASE_ANIS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d1e9, function_type: PhantomData};
}

// SoundGroup class functions
pub mod soundgroup {
    use super::*;

    pub const PLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> bool> = FunctionDef{address: 0x0043f513, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32, *const u32, i32, *const u32, u32, i32) -> *const u32> = FunctionDef{address: 0x00452b91, function_type: PhantomData};
}

// UBEntry class functions
pub mod ubentry {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u32, *const u32, u32, u32, u32, u32, u32, u32, *const u32, i32, i32) -> *const u32> = FunctionDef{address: 0x004f8b35, function_type: PhantomData};
}

// UIBarGraphRenderer class functions
pub mod uibargraphrenderer {
    use super::*;

    pub const POINT_TO_GRAPH_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32, i32, i32, i32, i32, *const i32, *const i32)> = FunctionDef{address: 0x005324c5, function_type: PhantomData};
    pub const RENDER_XLABELS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005325f5, function_type: PhantomData};
    pub const RENDER_GRAPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x006239d9, function_type: PhantomData};
}

// UIButton class functions
pub mod uibutton {
    use super::*;

    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004197a0, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041b26d, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0044284b, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00443450, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32)> = FunctionDef{address: 0x004437cf, function_type: PhantomData};
    pub const LOAD_TAIL_0X4D2E3A: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u16, u32, u32, u32, u32, u32, u8, u32, u32)> = FunctionDef{address: 0x004d2e3a, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d35ab, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d3635, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x004e0c83, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004e9989, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004e99ee, function_type: PhantomData};
    pub const HANDLE_MOUSE_WHEEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004f14e7, function_type: PhantomData};
    pub const VF_RETURN1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00606cdf, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00620aae, function_type: PhantomData};
}

// UICallbackMgr class functions
pub mod uicallbackmgr {
    use super::*;

    pub const DO_ACTION: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, i32)> = FunctionDef{address: 0x0041ab24, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004f1daf, function_type: PhantomData};
    pub const ADD_ACTION: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const u32, u8)> = FunctionDef{address: 0x00512687, function_type: PhantomData};
    pub const ADD_SELECT_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, i32, u8)> = FunctionDef{address: 0x00514e63, function_type: PhantomData};
    pub const ADD_HIDE_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, i32, u8)> = FunctionDef{address: 0x005164a8, function_type: PhantomData};
    pub const ADD_SHOW_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, i32, u8)> = FunctionDef{address: 0x005167af, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "fastcall" fn(i32) -> u8> = FunctionDef{address: 0x0051f409, function_type: PhantomData};
    pub const ADD_GLOBAL_TRIGGER: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void)> = FunctionDef{address: 0x0058ec81, function_type: PhantomData};
    pub const REMOVE_GLOBAL_TRIGGER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x00593025, function_type: PhantomData};
    pub const REMOVE_ACTION: FunctionDef<unsafe extern "stdcall" fn(*const c_void, u32)> = FunctionDef{address: 0x00620891, function_type: PhantomData};
}

// UIControl class functions
pub mod uicontrol {
    use super::*;

    pub const HIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004018d5, function_type: PhantomData};
    pub const FILL_CANVASES_TAIL_0X40D929: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32, u8, u32, u8) -> u32> = FunctionDef{address: 0x0040d929, function_type: PhantomData};
    pub const GET_DC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0040e969, function_type: PhantomData};
    pub const RELEASE_DC: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0040e9cd, function_type: PhantomData};
    pub const SET_TEXT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i8, u32, u32)> = FunctionDef{address: 0x0040eabf, function_type: PhantomData};
    pub const UILOAD_ANIMATION: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const i8) -> bool> = FunctionDef{address: 0x004176ce, function_type: PhantomData};
    pub const USE_TOOLTIP_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00418a49, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004195ae, function_type: PhantomData};
    pub const DRAW_ICON: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x0041994f, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041a808, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041acbb, function_type: PhantomData};
    pub const SET_TEXT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i8)> = FunctionDef{address: 0x0041afb5, function_type: PhantomData};
    pub const FILL_CANVASES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x0041bce8, function_type: PhantomData};
    pub const DYNAMIC_RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32)> = FunctionDef{address: 0x004328ae, function_type: PhantomData};
    pub const HIT_TEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> i8> = FunctionDef{address: 0x004420b2, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00442493, function_type: PhantomData};
    pub const HIT_TEST_TAIL_0X44283E: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0044283e, function_type: PhantomData};
    pub const SELECT_TRIGGER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443365, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004435b9, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0044361a, function_type: PhantomData};
    pub const DESELECT_TRIGGER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004438dd, function_type: PhantomData};
    pub const SET_IMAGE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x004b1a32, function_type: PhantomData};
    pub const SET_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, bool)> = FunctionDef{address: 0x004b1aa0, function_type: PhantomData};
    pub const USE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool)> = FunctionDef{address: 0x004b1f89, function_type: PhantomData};
    pub const FILL_CANVASES_TAIL_0X4B3544: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8)> = FunctionDef{address: 0x004b3544, function_type: PhantomData};
    pub const FILL_CANVASES_TAIL_0X4B3561: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u32, u8, u8, u32, u8, u32, u32, u32, u8, u32)> = FunctionDef{address: 0x004b3561, function_type: PhantomData};
    pub const ADD_IMAGE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004d2b40, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d32c9, function_type: PhantomData};
    pub const ADJUST_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004d483e, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d4909, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004e0996, function_type: PhantomData};
    pub const SET_ICON_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32, u8, i32, i32)> = FunctionDef{address: 0x004e9332, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004e95ea, function_type: PhantomData};
    pub const SET_ICON_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32)> = FunctionDef{address: 0x004ee2ba, function_type: PhantomData};
    pub const SET_ICON_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, bool, i32, i32)> = FunctionDef{address: 0x004faa82, function_type: PhantomData};
    pub const SET_ICON_PARMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u8, i32, i32)> = FunctionDef{address: 0x004fab40, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050fe83, function_type: PhantomData};
    pub const GET_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0058c4aa, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00620b43, function_type: PhantomData};
    pub const SET_IMAGE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00620b61, function_type: PhantomData};
}

// UIEditableText class functions
pub mod uieditabletext {
    use super::*;

    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004197d1, function_type: PhantomData};
    pub const HIT_TEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> u32> = FunctionDef{address: 0x0041a864, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0046629f, function_type: PhantomData};
    pub const UNFOCUS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004662c2, function_type: PhantomData};
    pub const FOCUS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004663ad, function_type: PhantomData};
    pub const SET_TEXT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x00469d78, function_type: PhantomData};
    pub const HANDLE_KEY_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> u32> = FunctionDef{address: 0x0046c74f, function_type: PhantomData};
    pub const HANDLE_CHAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0046c7d9, function_type: PhantomData};
    pub const HANDLE_KEY_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> u32> = FunctionDef{address: 0x0046c8a4, function_type: PhantomData};
    pub const CHECK_LENGTH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b236a, function_type: PhantomData};
    pub const SET_TEXT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32, u32)> = FunctionDef{address: 0x004b239a, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3779, function_type: PhantomData};
    pub const INIT_CURSORS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004d41be, function_type: PhantomData};
    pub const ADJUST_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004d4e51, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ec3bb, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x00502f26, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00510cee, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0058c652, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00620188, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00620224, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00620299, function_type: PhantomData};
    pub const HANDLE_DOUBLE_CLICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x006202b2, function_type: PhantomData};
    pub const FIND_CHARACTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x006202dd, function_type: PhantomData};
    pub const FIND_TEXT_WIDTH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32) -> i32> = FunctionDef{address: 0x00620487, function_type: PhantomData};
    pub const FIND_CHAR_WIDTH: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x006204bf, function_type: PhantomData};
}

// UIElement class functions
pub mod uielement {
    use super::*;

    pub const SET_FLAG: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i8)> = FunctionDef{address: 0x004014ac, function_type: PhantomData};
    pub const DIRTY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00401802, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004018c6, function_type: PhantomData};
    pub const GET_ELEMENT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x0040760c, function_type: PhantomData};
    pub const NULLSUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0040eab5, function_type: PhantomData};
    pub const LOAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> u8> = FunctionDef{address: 0x0041215f, function_type: PhantomData};
    pub const GET_SCREEN_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00418c5f, function_type: PhantomData};
    pub const ENABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041914b, function_type: PhantomData};
    pub const DISABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00419191, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041ac49, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041adf1, function_type: PhantomData};
    pub const HANDLE_DOUBLE_CLICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32)> = FunctionDef{address: 0x0041eabe, function_type: PhantomData};
    pub const VF_RETURN1_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00429d0f, function_type: PhantomData};
    pub const SET_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00432346, function_type: PhantomData};
    pub const HIT_TEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> u32> = FunctionDef{address: 0x0044201f, function_type: PhantomData};
    pub const GET_ELEMENT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> *const i32> = FunctionDef{address: 0x004422fd, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00442562, function_type: PhantomData};
    pub const HIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004425ac, function_type: PhantomData};
    pub const UNFOCUS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004431f6, function_type: PhantomData};
    pub const FOCUS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443235, function_type: PhantomData};
    pub const DESELECT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004433d8, function_type: PhantomData};
    pub const SELECT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443414, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004435a8, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0044360a, function_type: PhantomData};
    pub const SET_TOOLTIP_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00443bfc, function_type: PhantomData};
    pub const SET_LAYOUT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004b203f, function_type: PhantomData};
    pub const STRING_TO_POS_TAIL_0X4D2E2C: FunctionDef<unsafe extern "stdcall" fn(u32, u32, *const u32)> = FunctionDef{address: 0x004d2e2c, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d2edb, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const u32) -> u32> = FunctionDef{address: 0x004d2fdb, function_type: PhantomData};
    pub const STRING_TO_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32)> = FunctionDef{address: 0x004d3174, function_type: PhantomData};
    pub const STRING_TO_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32)> = FunctionDef{address: 0x004d322a, function_type: PhantomData};
    pub const ADJUST_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004d481d, function_type: PhantomData};
    pub const RELOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> u8> = FunctionDef{address: 0x004d5777, function_type: PhantomData};
    pub const HANDLE_MOUSE_WHEEL_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x004de381, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004e0bc1, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x004e9a10, function_type: PhantomData};
    pub const HANDLE_MOUSE_WHEEL_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004f14df, function_type: PhantomData};
    pub const SET_ALIAS_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004ffb8b, function_type: PhantomData};
    pub const CLICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00506f04, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050f8e7, function_type: PhantomData};
    pub const REGISTERIT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x005774bf, function_type: PhantomData};
    pub const SET_GLOBAL_GRAYED: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a0d64, function_type: PhantomData};
    pub const VF_RETURN1_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x00606ce7, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0062016a, function_type: PhantomData};
}

// UIGraph class functions
pub mod uigraph {
    use super::*;

    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b2aab, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3d36, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d5c00, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00503382, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050340c, function_type: PhantomData};
    pub const SET_GRAPH_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0051a5ef, function_type: PhantomData};
    pub const INIT_DEFAULT_VALUES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0051a646, function_type: PhantomData};
    pub const ADD_POINT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, *const u32, u32, i32)> = FunctionDef{address: 0x00530614, function_type: PhantomData};
    pub const ADD_POINT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i16, *const u32)> = FunctionDef{address: 0x005307ec, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00531d67, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00623678, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0062369a, function_type: PhantomData};
}

// UIGraphRenderer class functions
pub mod uigraphrenderer {
    use super::*;

    pub const ROUND_UP_MAX: FunctionDef<unsafe extern "stdcall" fn(i32) -> i32> = FunctionDef{address: 0x0052fe2d, function_type: PhantomData};
}

// UIImage class functions
pub mod uiimage {
    use super::*;

    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443cbf, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3509, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050295e, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00606fd2, function_type: PhantomData};
}

// UIImageSet class functions
pub mod uiimageset {
    use super::*;

    pub const HIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004426ea, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044273e, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d3383, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3e91, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004dca28, function_type: PhantomData};
    pub const SET_STATUS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32)> = FunctionDef{address: 0x004f1b13, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00503054, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00512259, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00512275, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00622fd7, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x00622ff9, function_type: PhantomData};
}

// UILayout class functions
pub mod uilayout {
    use super::*;

    pub const GET_ELEMENT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x00407625, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x0041952b, function_type: PhantomData};
    pub const REMOVE_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0041ae42, function_type: PhantomData};
    pub const BRING_TO_FRONT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0041aeb1, function_type: PhantomData};
    pub const VF_RETURN1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i16) -> u32> = FunctionDef{address: 0x0041ebaa, function_type: PhantomData};
    pub const GET_ELEMENT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> i32> = FunctionDef{address: 0x0044210d, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443b70, function_type: PhantomData};
    pub const HANDLE_CHAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0046c41d, function_type: PhantomData};
    pub const SAVE_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0047abb1, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b1b86, function_type: PhantomData};
    pub const ADD_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004b206c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d4997, function_type: PhantomData};
    pub const ADJUST_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u8> = FunctionDef{address: 0x004d4e0e, function_type: PhantomData};
    pub const RELOAD_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004d5663, function_type: PhantomData};
    pub const RELOAD_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x004d57dc, function_type: PhantomData};
    pub const SORT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004d7ba2, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004ffbe9, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005023d4, function_type: PhantomData};
    pub const LOAD_ELEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x0050f61a, function_type: PhantomData};
    pub const LOAD_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> u32> = FunctionDef{address: 0x0050f720, function_type: PhantomData};
    pub const LOAD_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x0050f7d3, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050f9df, function_type: PhantomData};
    pub const LOAD_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const u32)> = FunctionDef{address: 0x0050fe71, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0058c88e, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0058c8b4, function_type: PhantomData};
    pub const HANDLE_DOUBLE_CLICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0058ce2e, function_type: PhantomData};
    pub const LOAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> u32> = FunctionDef{address: 0x00592b03, function_type: PhantomData};
}

// UILineGraphRenderer class functions
pub mod uilinegraphrenderer {
    use super::*;

    pub const RENDER_GRAPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0053211d, function_type: PhantomData};
}

// UIListBox class functions
pub mod uilistbox {
    use super::*;

    pub const RECALC_SCROLL_BAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00417645, function_type: PhantomData};
    pub const ABSOLUTE_SCROLL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8, i8)> = FunctionDef{address: 0x00417695, function_type: PhantomData};
    pub const LOCAL_RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x00417a8e, function_type: PhantomData};
    pub const ADD_STRING_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const i32, *const i32, *const i32, u8, *const i32, u32, *const i32)> = FunctionDef{address: 0x00417f79, function_type: PhantomData};
    pub const ITEM_NOW_VISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x00418372, function_type: PhantomData};
    pub const ADD_STRING_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const i32) -> *const c_void> = FunctionDef{address: 0x00418504, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004188de, function_type: PhantomData};
    pub const SET_SELECTED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8)> = FunctionDef{address: 0x004189e8, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00418a71, function_type: PhantomData};
    pub const HIT_TEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x00418ae2, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00418af4, function_type: PhantomData};
    pub const VISIBLE_TO_ABSOLUTE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x00418b03, function_type: PhantomData};
    pub const SET_ITEM_VISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8)> = FunctionDef{address: 0x00418bfb, function_type: PhantomData};
    pub const GET_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x0041ee59, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443b9e, function_type: PhantomData};
    pub const HANDLE_DOUBLE_CLICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004ca5c0, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d38fa, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d393f, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004d4afe, function_type: PhantomData};
    pub const SET_SCROLL_BAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004d4b7f, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ec999, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004ed29a, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004ed344, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004ed3d4, function_type: PhantomData};
    pub const ABSOLUTE_TO_VISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x004ed6d2, function_type: PhantomData};
    pub const HANDLE_MOUSE_WHEEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004ed732, function_type: PhantomData};
    pub const RESTORE_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ef81c, function_type: PhantomData};
    pub const ADD_STRING_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, i32, i32, i32, i32, i32, u32, i32) -> u32> = FunctionDef{address: 0x004f0331, function_type: PhantomData};
    pub const GET_ITEM_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32) -> bool> = FunctionDef{address: 0x004f05b2, function_type: PhantomData};
    pub const ITEM_NOW_INVISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x004f984e, function_type: PhantomData};
    pub const REMOVE_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004f9908, function_type: PhantomData};
    pub const INCREMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> u32> = FunctionDef{address: 0x004f9ffa, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00502c27, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005119ea, function_type: PhantomData};
    pub const HANDLE_CHAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00533186, function_type: PhantomData};
    pub const HANDLE_KEY_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> u32> = FunctionDef{address: 0x0053337e, function_type: PhantomData};
    pub const SET_ITEM_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32)> = FunctionDef{address: 0x005aecdc, function_type: PhantomData};
    pub const SET_ITEM_ICON: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i8, *const i8)> = FunctionDef{address: 0x005aed6d, function_type: PhantomData};
    pub const MOVE_SELECTION_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00622bb3, function_type: PhantomData};
    pub const MOVE_SELECTION_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00622cad, function_type: PhantomData};
    pub const IS_ITEM_SELECTED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00622dcb, function_type: PhantomData};
    pub const FIND_ITEM_ABSOLUTE_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x00622e92, function_type: PhantomData};
}

// UIListBoxEntry class functions
pub mod uilistboxentry {
    use super::*;

    pub const CALC_SIZE: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x00417c8c, function_type: PhantomData};
    pub const SET_NORMAL_ICON: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8)> = FunctionDef{address: 0x00417e94, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u16, *const i32, *const i32, *const i32, *const i32, u8) -> *const i32> = FunctionDef{address: 0x004181f7, function_type: PhantomData};
    pub const SET_SELECTED_ICON: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8)> = FunctionDef{address: 0x0047098b, function_type: PhantomData};
    pub const SET_GRAYED_ICON: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8)> = FunctionDef{address: 0x00474c26, function_type: PhantomData};
}

// UIListBoxItem class functions
pub mod uilistboxitem {
    use super::*;

    pub const FIND_ENTRY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i32> = FunctionDef{address: 0x00417c59, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u16, *const i32, *const i32, *const i32, u8, *const i32, *const i32, *const i32) -> *const u32> = FunctionDef{address: 0x00418000, function_type: PhantomData};
    pub const CALC_SIZE: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0041848c, function_type: PhantomData};
    pub const SET_JUSTIFY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x004185f6, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x0041863b, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00418788, function_type: PhantomData};
    pub const RENDER_TEXT_ENTRIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, i32, u32, i32, u32)> = FunctionDef{address: 0x004ecba7, function_type: PhantomData};
    pub const RENDER_ICON_ENTRIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32)> = FunctionDef{address: 0x004ece25, function_type: PhantomData};
    pub const GET_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const i32> = FunctionDef{address: 0x004f0571, function_type: PhantomData};
    pub const ADD_ENTRY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8, *const u32, *const i32, u32, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x00531863, function_type: PhantomData};
    pub const DISABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0058f57c, function_type: PhantomData};
    pub const SET_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x005aebf5, function_type: PhantomData};
    pub const SET_NORMAL_ICON: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32)> = FunctionDef{address: 0x005aed23, function_type: PhantomData};
    pub const SET_SELECTED_ICON: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32)> = FunctionDef{address: 0x00622b75, function_type: PhantomData};
}

// UIMessage class functions
pub mod uimessage {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, u32, i32, u8, u8) -> *const u32> = FunctionDef{address: 0x0049c96e, function_type: PhantomData};
    pub const COPY_CTOR_0X49CB7F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0049cb7f, function_type: PhantomData};
}

// UIMessageQueue class functions
pub mod uimessagequeue {
    use super::*;

    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004197fc, function_type: PhantomData};
    pub const ADD_MESSAGE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, u32, i32, i32, i8) -> u32> = FunctionDef{address: 0x0049c6d7, function_type: PhantomData};
    pub const ADD_MESSAGE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, *const u32, *const u32, bool, bool) -> u32> = FunctionDef{address: 0x0049cd46, function_type: PhantomData};
    pub const ADD_MESSAGE_2: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, *const u32, *const u32, bool, bool)> = FunctionDef{address: 0x0049cf34, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x004c6d4e, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d42b1, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d4dcb, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d58ad, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004facad, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fad0f, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00503078, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00622a6a, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00622b32, function_type: PhantomData};
}

// UIPointGraphRenderer class functions
pub mod uipointgraphrenderer {
    use super::*;

    pub const CALC_DISPLAY_RANGES: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x0052f46b, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x00531dbd, function_type: PhantomData};
    pub const RENDER_POINT_LABEL: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const u32, *const i32, u32, u32)> = FunctionDef{address: 0x00531ec5, function_type: PhantomData};
    pub const RENDER_LABELS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32)> = FunctionDef{address: 0x005325da, function_type: PhantomData};
    pub const RENDER_AXIS_LINES: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const u32)> = FunctionDef{address: 0x005328f4, function_type: PhantomData};
    pub const RENDER_YLABELS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32)> = FunctionDef{address: 0x0053296d, function_type: PhantomData};
    pub const POINT_TO_GRAPH_POS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32, *const u32, i32, i32, i32, i32, *const i32, *const i32)> = FunctionDef{address: 0x00623b0b, function_type: PhantomData};
    pub const RENDER_XLABELS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32)> = FunctionDef{address: 0x00623c1d, function_type: PhantomData};
    pub const RENDER_GRAPH: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32)> = FunctionDef{address: 0x00623eb8, function_type: PhantomData};
}

// UIRadioSet class functions
pub mod uiradioset {
    use super::*;

    pub const VALIDATE_SELECTED_BUTTON: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i8) -> *const i32> = FunctionDef{address: 0x004179de, function_type: PhantomData};
    pub const SELECT_BUTTON: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004438fb, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d39ef, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d4c0e, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d57e7, function_type: PhantomData};
    pub const REMOVE_BUTTON: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004e0d9a, function_type: PhantomData};
    pub const ADD_BUTTON: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004e9cde, function_type: PhantomData};
    pub const HANDLE_MOUSE_WHEEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004f1515, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00502a12, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00502aca, function_type: PhantomData};
}

// UIScrollBar class functions
pub mod uiscrollbar {
    use super::*;

    pub const RECALC_THUMB_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041755a, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b22a2, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d37f8, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d38b9, function_type: PhantomData};
    pub const ADJUST_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u8> = FunctionDef{address: 0x004d4501, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004e221c, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e234d, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32)> = FunctionDef{address: 0x004e23cd, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32)> = FunctionDef{address: 0x004e2454, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004e262c, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00502eb7, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00511212, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00620636, function_type: PhantomData};
}

// UIScrollingRegion class functions
pub mod uiscrollingregion {
    use super::*;

    pub const VF_RETURN0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004010e1, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443981, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3e23, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d4c85, function_type: PhantomData};
    pub const CLEAR_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004df638, function_type: PhantomData};
    pub const DEPOPULATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004e0cd1, function_type: PhantomData};
    pub const POPULATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32, i32, i32, i8) -> u32> = FunctionDef{address: 0x004e90c2, function_type: PhantomData};
    pub const SET_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004e9fea, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ea015, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00502fe5, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00503003, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x005125d8, function_type: PhantomData};
    pub const SET_SCROLL_BAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00606db7, function_type: PhantomData};
    pub const HANDLE_CHAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00622ef8, function_type: PhantomData};
    pub const SELECT_NEXT_BUTTON: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00622f18, function_type: PhantomData};
}

// UIStatusImage class functions
pub mod uistatusimage {
    use super::*;

    pub const SET_STATUS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32)> = FunctionDef{address: 0x0041cefc, function_type: PhantomData};
    pub const SET_STATUS_TAIL_0X4323DE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004323de, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004329c7, function_type: PhantomData};
    pub const SET_TRANSITION_VALUES: FunctionDef<unsafe extern "cdecl" fn(bool, i32, u32)> = FunctionDef{address: 0x00467963, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d3add, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3b1e, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d3de0, function_type: PhantomData};
    pub const HIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ef9f1, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004efa36, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00502b10, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00510f33, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006229dd, function_type: PhantomData};
}

// UIText class functions
pub mod uitext {
    use super::*;

    pub const SET_TEXT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool, u32, u32)> = FunctionDef{address: 0x0040ea06, function_type: PhantomData};
    pub const RECALC_SCROLL_BAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040eaa0, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041a476, function_type: PhantomData};
    pub const SET_TEXT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool)> = FunctionDef{address: 0x0041af26, function_type: PhantomData};
    pub const FIT_TO_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041b0bb, function_type: PhantomData};
    pub const FILL_CANVASES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0041bf1d, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d367a, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d36bf, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d4947, function_type: PhantomData};
    pub const SET_SCROLL_BAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004d4c5d, function_type: PhantomData};
    pub const SET_SCROLL_BAR_0X4D4D86: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d4d86, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005029b0, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005029f4, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00510a60, function_type: PhantomData};
    pub const HANDLE_MOUSE_WHEEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32, i32) -> u32> = FunctionDef{address: 0x00589de4, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00606dc1, function_type: PhantomData};
}

// UIView class functions
pub mod uiview {
    use super::*;

    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052059c, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0060a8d2, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00620a72, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x00620a90, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00620aa9, function_type: PhantomData};
}

// UpdateGroup class functions
pub mod updategroup {
    use super::*;

    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00624bf3, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00624cd7, function_type: PhantomData};
}

// UpdateHandler class functions
pub mod updatehandler {
    use super::*;

    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00624e20, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00624f1c, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00624f3a, function_type: PhantomData};
    pub const PRUNE_UPDATE_GROUPS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00624fb6, function_type: PhantomData};
    pub const NOTIFY_DONE: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x006265c3, function_type: PhantomData};
}

// ZLibBuffer class functions
pub mod zlibbuffer {
    use super::*;

    pub const ALLOCATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> u32> = FunctionDef{address: 0x0040785e, function_type: PhantomData};
}

// ZLibControl class functions
pub mod zlibcontrol {
    use super::*;

    pub const GET_BUFFER: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32)> = FunctionDef{address: 0x0040782e, function_type: PhantomData};
    pub const Z_BUFFER_ALLOC: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32)> = FunctionDef{address: 0x00407898, function_type: PhantomData};
    pub const DECOMPRESS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, i32) -> u32> = FunctionDef{address: 0x00408c1f, function_type: PhantomData};
}

// ZTAIMgr class functions
pub mod ztaimgr {
    use super::*;

    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0041e1bc, function_type: PhantomData};
    pub const F_GUEST_ROUTINE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x004224b0, function_type: PhantomData};
    pub const F_GUEST_ROUTINE_F: FunctionDef<unsafe extern "stdcall" fn(u32, u32) -> bool> = FunctionDef{address: 0x004224f5, function_type: PhantomData};
    pub const F_FACE_TOWARD_FOOD: FunctionDef<unsafe extern "stdcall" fn(*const u8, *const u8) -> u32> = FunctionDef{address: 0x0042662c, function_type: PhantomData};
    pub const F_FACE_TOWARD_FOOD_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const u8) -> bool> = FunctionDef{address: 0x00426665, function_type: PhantomData};
    pub const F_FACE_TOWARD_TARGET: FunctionDef<unsafe extern "stdcall" fn(*const c_void, *const u8) -> u32> = FunctionDef{address: 0x00426e50, function_type: PhantomData};
    pub const F_FACE_TOWARD_TARGET_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const c_void) -> bool> = FunctionDef{address: 0x00426ed9, function_type: PhantomData};
    pub const F_PLAY_SET_TERRAIN_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x004314d6, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434aa2, function_type: PhantomData};
    pub const EXECUTE_CALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i32, *const u8) -> bool> = FunctionDef{address: 0x00436065, function_type: PhantomData};
    pub const CONVERT_CONSTANT_PARAM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const u32) -> i32> = FunctionDef{address: 0x0043637e, function_type: PhantomData};
    pub const GET_RANDOM_Y: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0043dcc7, function_type: PhantomData};
    pub const GET_RANDOM_X: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0043dcf2, function_type: PhantomData};
    pub const F_EXIT_BUILDING: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const u8)> = FunctionDef{address: 0x004a7744, function_type: PhantomData};
    pub const F_EXIT_BUILDING_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x004a777e, function_type: PhantomData};
    pub const F_KEEPER_ROUTINE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x004a872b, function_type: PhantomData};
    pub const F_KEEPER_ROUTINE_F: FunctionDef<unsafe extern "stdcall" fn(u32, *const i32) -> bool> = FunctionDef{address: 0x004a8763, function_type: PhantomData};
    pub const F_MAINT_ROUTINE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x004a941a, function_type: PhantomData};
    pub const F_MAINT_ROUTINE_F: FunctionDef<unsafe extern "stdcall" fn(u32, u32) -> bool> = FunctionDef{address: 0x004a945f, function_type: PhantomData};
    pub const IS_SLOW_MOVE_FUNCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004a9b17, function_type: PhantomData};
    pub const IS_MEDIUM_MOVE_FUNCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004a9f38, function_type: PhantomData};
    pub const IS_FAST_MOVE_FUNCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004aa05a, function_type: PhantomData};
    pub const F_SHOW_PREDATOR: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const u8) -> u32> = FunctionDef{address: 0x0050e6fa, function_type: PhantomData};
    pub const F_SHOW_PREDATOR_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x0050e764, function_type: PhantomData};
    pub const F_HIDE_PREDATOR: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x0050e816, function_type: PhantomData};
    pub const F_HIDE_PREDATOR_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const u8) -> bool> = FunctionDef{address: 0x0050e879, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00525961, function_type: PhantomData};
    pub const INIT_AIPARAMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0052599f, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005267b0, function_type: PhantomData};
    pub const F_CAUGHT_PREY: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const u8) -> u32> = FunctionDef{address: 0x00588c2d, function_type: PhantomData};
    pub const F_DUST_BALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i8) -> bool> = FunctionDef{address: 0x00588d47, function_type: PhantomData};
    pub const F_DUST_BALL_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> bool> = FunctionDef{address: 0x00588f69, function_type: PhantomData};
    pub const F_GUIDE_ROUTINE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x0058a953, function_type: PhantomData};
    pub const F_GUIDE_ROUTINE_F: FunctionDef<unsafe extern "stdcall" fn(u32, u32) -> bool> = FunctionDef{address: 0x0058a998, function_type: PhantomData};
    pub const F_CAUGHT_PREY_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x005a593f, function_type: PhantomData};
    pub const F_TARGET_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> bool> = FunctionDef{address: 0x005a5b0a, function_type: PhantomData};
    pub const F_TARGET_BUILDING_F: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> bool> = FunctionDef{address: 0x005a5b71, function_type: PhantomData};
    pub const F_END_TRICK: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x005a69e6, function_type: PhantomData};
    pub const F_END_TRICK_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x005a6a22, function_type: PhantomData};
    pub const F_ENTER_BUILDING: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool)> = FunctionDef{address: 0x005ad3f2, function_type: PhantomData};
    pub const F_ENTER_BUILDING_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x005ad42c, function_type: PhantomData};
    pub const F_PLAY_SET_TANK_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const c_void) -> u32> = FunctionDef{address: 0x005b2be5, function_type: PhantomData};
    pub const F_SPRAY_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const u32) -> bool> = FunctionDef{address: 0x0060caad, function_type: PhantomData};
    pub const F_HATCH_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x0060cacb, function_type: PhantomData};
    pub const F_HATCH: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const u8) -> u32> = FunctionDef{address: 0x0060cae0, function_type: PhantomData};
    pub const F_KILL_PREY_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const u8) -> bool> = FunctionDef{address: 0x0060cb25, function_type: PhantomData};
    pub const F_KILL_PREY: FunctionDef<unsafe extern "stdcall" fn(*const u8, *const u8) -> u32> = FunctionDef{address: 0x0060cb3a, function_type: PhantomData};
    pub const F_DIE_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x0060cbb3, function_type: PhantomData};
    pub const F_DIE: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const u8) -> u32> = FunctionDef{address: 0x0060cbc8, function_type: PhantomData};
    pub const F_RETURN_TO_BUILDING_F: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32) -> bool> = FunctionDef{address: 0x0060cc66, function_type: PhantomData};
    pub const F_RETURN_TO_BUILDING: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const bool)> = FunctionDef{address: 0x0060cc7b, function_type: PhantomData};
}

// ZTAdvTerrainMgr class functions
pub mod ztadvterrainmgr {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00419e14, function_type: PhantomData};
    pub const SETUP_RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00463e60, function_type: PhantomData};
    pub const SET_GROUND_IMAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, i32) -> i8> = FunctionDef{address: 0x004ac218, function_type: PhantomData};
    pub const RENDER_SHAPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004adff8, function_type: PhantomData};
    pub const RENDER_PASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32, i32, i32, *const u32) -> u32> = FunctionDef{address: 0x004ae4b3, function_type: PhantomData};
    pub const SET_AUX_IMAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const c_void)> = FunctionDef{address: 0x004aecb2, function_type: PhantomData};
    pub const SET_IMAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x004aede5, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005039cd, function_type: PhantomData};
    pub const STOP2D: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00503b7a, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050435b, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050458d, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00522470, function_type: PhantomData};
    pub const LOAD_TEXTURES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005224b9, function_type: PhantomData};
    pub const LOAD_TEXTURES_TAIL_0X5229C1: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u32, u32, u32, u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x005229c1, function_type: PhantomData};
    pub const START2D: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00522bd4, function_type: PhantomData};
    pub const START_D3D: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00523ba3, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00525470, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(u8) -> *const u32> = FunctionDef{address: 0x005254af, function_type: PhantomData};
}

// ZTAmbient class functions
pub mod ztambient {
    use super::*;

    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00420519, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00420547, function_type: PhantomData};
    pub const CALC_SHADOW_WORLD_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00433cad, function_type: PhantomData};
    pub const UPDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434e9c, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00450261, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a7fd, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004fc145, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fc160, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004fc3aa, function_type: PhantomData};
    pub const INIT_STATUS_VARS_TAIL_0X4FC4D5: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u32, u32, u32, u8, u8, u8, u32, u32, u32)> = FunctionDef{address: 0x004fc4d5, function_type: PhantomData};
}

// ZTAmbientType class functions
pub mod ztambienttype {
    use super::*;

    pub const GET_NAME_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00401897, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401b46, function_type: PhantomData};
    pub const GET_HELP_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00401faa, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040fd7f, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa730, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u8> = FunctionDef{address: 0x004c2ec9, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004fc358, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0051ca20, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051cd83, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cc85, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x0057cccb, function_type: PhantomData};
}

// ZTAnimal class functions
pub mod ztanimal {
    use super::*;

    pub const CALC_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00410675, function_type: PhantomData};
    pub const GET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00410685, function_type: PhantomData};
    pub const GET_UNDERWATER: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004107c3, function_type: PhantomData};
    pub const GET_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004107d4, function_type: PhantomData};
    pub const GET_FOOTPRINT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> *const u32> = FunctionDef{address: 0x00410803, function_type: PhantomData};
    pub const IS_HUNGRY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00411a8f, function_type: PhantomData};
    pub const GET_HABITAT_RATING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x00411afd, function_type: PhantomData};
    pub const SET_HOME_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00411b92, function_type: PhantomData};
    pub const GET_IDLE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x00413582, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004135d9, function_type: PhantomData};
    pub const PREYS_ON_MAN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004138f0, function_type: PhantomData};
    pub const IS_IN_PREY_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x0041391d, function_type: PhantomData};
    pub const SET_TERRAIN_MODE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8)> = FunctionDef{address: 0x004139c9, function_type: PhantomData};
    pub const DIAGONAL_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004142dc, function_type: PhantomData};
    pub const CLIFFS_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00414a26, function_type: PhantomData};
    pub const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> u32> = FunctionDef{address: 0x00414a73, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00414b13, function_type: PhantomData};
    pub const IS_WALKABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00414c7f, function_type: PhantomData};
    pub const RECALC_HOME_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00416185, function_type: PhantomData};
    pub const GET_HOME_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004161da, function_type: PhantomData};
    pub const CLEAR_PREY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004163ae, function_type: PhantomData};
    pub const IS_UNHAPPY_WITH_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00418b8c, function_type: PhantomData};
    pub const IS_DOING_SOMETHING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00420fed, function_type: PhantomData};
    pub const F_OTHER_ANIMAL_ANGRY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004216c5, function_type: PhantomData};
    pub const F_MATE_GONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004219fb, function_type: PhantomData};
    pub const F_OTHER_ANIMAL_SICK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004235f1, function_type: PhantomData};
    pub const CAN_SERVICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00423f00, function_type: PhantomData};
    pub const ADD_CHANGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0042648c, function_type: PhantomData};
    pub const FACE_TOWARD_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042661b, function_type: PhantomData};
    pub const TILE_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void, bool) -> bool> = FunctionDef{address: 0x004273ec, function_type: PhantomData};
    pub const STOP_EVERYTHING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool, bool)> = FunctionDef{address: 0x00427664, function_type: PhantomData};
    pub const FORCE_UIUPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004279c3, function_type: PhantomData};
    pub const IS_PREATTACK: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x0042fad3, function_type: PhantomData};
    pub const EVALUATE_ESCAPE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0042fffa, function_type: PhantomData};
    pub const F_GET_MATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool) -> i32> = FunctionDef{address: 0x00430a19, function_type: PhantomData};
    pub const F_MATE_AVAILABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x00430bc4, function_type: PhantomData};
    pub const F_CHECK_REPRODUCTION: FunctionDef<unsafe extern "fastcall" fn(*const i32) -> bool> = FunctionDef{address: 0x0043103b, function_type: PhantomData};
    pub const IS_WALKABLE_BY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00431696, function_type: PhantomData};
    pub const GET_ONLY_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00431b47, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00433933, function_type: PhantomData};
    pub const GET_MOVE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> *const i8> = FunctionDef{address: 0x00436eec, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00436f11, function_type: PhantomData};
    pub const UPDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00436f32, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00436f5c, function_type: PhantomData};
    pub const DO_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00437102, function_type: PhantomData};
    pub const GET_KEEP_MOVING: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x00437426, function_type: PhantomData};
    pub const IS_NEED_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3) -> bool> = FunctionDef{address: 0x004374f5, function_type: PhantomData};
    pub const NEEDS_BREATH: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x0043750c, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0043754f, function_type: PhantomData};
    pub const INTO_NEW_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00437572, function_type: PhantomData};
    pub const DO_CONDITIONALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00437620, function_type: PhantomData};
    pub const DO_BOXED_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004377fc, function_type: PhantomData};
    pub const DO_EGG_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00437860, function_type: PhantomData};
    pub const UPDATE_STATUS_VARIABLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004378df, function_type: PhantomData};
    pub const DO_SLEEP_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004384ba, function_type: PhantomData};
    pub const DO_ESCAPED_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438514, function_type: PhantomData};
    pub const DO_REPRODUCE_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004385e5, function_type: PhantomData};
    pub const DO_BABY_TO_ADULT_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438663, function_type: PhantomData};
    pub const DO_SOCIAL_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004386a9, function_type: PhantomData};
    pub const F_NUM_SAME_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043888e, function_type: PhantomData};
    pub const DO_HEALTH_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004389aa, function_type: PhantomData};
    pub const DO_BREATH_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004389f7, function_type: PhantomData};
    pub const DO_MURKY_WATER_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438a37, function_type: PhantomData};
    pub const DO_HUNGER_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438a79, function_type: PhantomData};
    pub const DO_BORED_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438ad7, function_type: PhantomData};
    pub const F_TILES_PER_ADULT_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00438b39, function_type: PhantomData};
    pub const F_COMPAT_ANIMALS_RATING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00438bd4, function_type: PhantomData};
    pub const DO_HABITAT_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438c47, function_type: PhantomData};
    pub const DO_KEEPER_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438d31, function_type: PhantomData};
    pub const DO_OTHER_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438e70, function_type: PhantomData};
    pub const DO_ZAP_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00438ebc, function_type: PhantomData};
    pub const DO_BUILDING_USE_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438f20, function_type: PhantomData};
    pub const DO_WATER_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438f6c, function_type: PhantomData};
    pub const FIND_PREY: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x0043954c, function_type: PhantomData};
    pub const CHECK_PREY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x0043971c, function_type: PhantomData};
    pub const F_NUM_SAME_ADULT_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x0043c175, function_type: PhantomData};
    pub const F_ANIMAL_SPACE_RATIO: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> f32> = FunctionDef{address: 0x0043c1be, function_type: PhantomData};
    pub const GET_AMBIENT_KEY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0043cc3f, function_type: PhantomData};
    pub const PICK_RANDOM_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> u32> = FunctionDef{address: 0x0043e363, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0043e440, function_type: PhantomData};
    pub const CLEAR_ESCAPE_INFO: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0043e763, function_type: PhantomData};
    pub const CLEAR_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0043e784, function_type: PhantomData};
    pub const SET_VISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0043f0d5, function_type: PhantomData};
    pub const GET_PREY_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004409e5, function_type: PhantomData};
    pub const SET_ESCAPED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x004409f8, function_type: PhantomData};
    pub const CAN_SLEEP_BE_SICK_EAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00440a37, function_type: PhantomData};
    pub const F_NUM_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00440cf6, function_type: PhantomData};
    pub const IS_EGG: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x00446c93, function_type: PhantomData};
    pub const IS_UNHAPPY_FOR_REPRODUCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00446d0d, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00449c94, function_type: PhantomData};
    pub const COMPARE_LT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> bool> = FunctionDef{address: 0x00453643, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00453cc6, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00453d63, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00455533, function_type: PhantomData};
    pub const GET_HAPPY_PCT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00467366, function_type: PhantomData};
    pub const GET_HUNGER_PCT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004678bf, function_type: PhantomData};
    pub const IS_VERY_UNHAPPY_WITH_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0046790e, function_type: PhantomData};
    pub const GET_HEALTH_PCT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004679c5, function_type: PhantomData};
    pub const CLEAR_STATE_VARIABLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046adf2, function_type: PhantomData};
    pub const SET_MAX_HEALTH: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004701e0, function_type: PhantomData};
    pub const VF_RETURN0_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00471c0f, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00478cff, function_type: PhantomData};
    pub const F_REMOVE_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004808ac, function_type: PhantomData};
    pub const GET_UNDESIRABLE_SCENERY_IN_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> *const i32> = FunctionDef{address: 0x00483979, function_type: PhantomData};
    pub const GET_SELL_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0048d21d, function_type: PhantomData};
    pub const NO_SHADOW_PART: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00492e27, function_type: PhantomData};
    pub const IS_HUNGRY_AND_FOODLESS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049d3e1, function_type: PhantomData};
    pub const SET_KEEPER_ARRIVES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0049f55d, function_type: PhantomData};
    pub const GET_FEEDING_PATH: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, u8) -> u32> = FunctionDef{address: 0x0049f6e8, function_type: PhantomData};
    pub const SET_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0049fb37, function_type: PhantomData};
    pub const CHASE_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004a4d5f, function_type: PhantomData};
    pub const GET_PATH_TO_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a5d60, function_type: PhantomData};
    pub const STOP_CHASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004a5e00, function_type: PhantomData};
    pub const F_IS_THERE_KEEPER_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a8624, function_type: PhantomData};
    pub const IS_SICKLY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a88cf, function_type: PhantomData};
    pub const PUT_DOWN_DIRT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004a8f89, function_type: PhantomData};
    pub const ADD_FACE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004d9a2f, function_type: PhantomData};
    pub const SET_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004e1d6b, function_type: PhantomData};
    pub const DROP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e1e4e, function_type: PhantomData};
    pub const GET_ICON_ZOOM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004edb32, function_type: PhantomData};
    pub const GET_ICON_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004ee5be, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9dac, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004f9e18, function_type: PhantomData};
    pub const IS_SELECTABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004fb70d, function_type: PhantomData};
    pub const STOP_EATING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004fd86e, function_type: PhantomData};
    pub const F_EAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004fd951, function_type: PhantomData};
    pub const F_FOOD_UNITS_ACTUALLY_EATEN: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x004fdb3a, function_type: PhantomData};
    pub const F_REDUCE_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x004fdbc9, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004fe296, function_type: PhantomData};
    pub const BOX: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00505941, function_type: PhantomData};
    pub const UNBOX: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> bool> = FunctionDef{address: 0x00505a6b, function_type: PhantomData};
    pub const CAN_CAPTURE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32) -> bool> = FunctionDef{address: 0x0050cd14, function_type: PhantomData};
    pub const CONSUME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0050e648, function_type: PhantomData};
    pub const WITHIN_PREATTACK_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x0050eae2, function_type: PhantomData};
    pub const SHOW_ESCAPED_ANIMAL_ALERT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058cb88, function_type: PhantomData};
    pub const REMOVE_FOOD_TARGET_FOR_ALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0059a955, function_type: PhantomData};
    pub const SET_DEATH_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0059b225, function_type: PhantomData};
    pub const DROP_TEST_FENCE_CHANCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059c4ba, function_type: PhantomData};
    pub const SET_EGG: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a5283, function_type: PhantomData};
    pub const SET_DYING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a5606, function_type: PhantomData};
    pub const TARGET_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> bool> = FunctionDef{address: 0x005a5a90, function_type: PhantomData};
    pub const CHECK_DO_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005a70c1, function_type: PhantomData};
    pub const DO_FOOD_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u16) -> u32> = FunctionDef{address: 0x005a745e, function_type: PhantomData};
    pub const ABORT_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005adb0a, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x005b24b3, function_type: PhantomData};
    pub const VF_RETURN0_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32) -> u8> = FunctionDef{address: 0x0060c9b8, function_type: PhantomData};
    pub const FIND_PLACE_TO_REST: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x00613512, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x00613641, function_type: PhantomData};
    pub const PICK_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x006137ec, function_type: PhantomData};
    pub const GET_HABITAT_FROM_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x006137f9, function_type: PhantomData};
    pub const BREAK_ESCAPE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x006137fe, function_type: PhantomData};
    pub const SET_REACHED_ESCAPE_TILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x006138c5, function_type: PhantomData};
    pub const SET_REACHED_ESCAPE_TRANSITION_TILE: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00613a1c, function_type: PhantomData};
    pub const SET_REACHED_ESCAPE_DESTINATION_TILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00613a60, function_type: PhantomData};
    pub const IS_ON_GRASS: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> bool> = FunctionDef{address: 0x00613bde, function_type: PhantomData};
    pub const CHANGE_TO_DIRT: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00613c0c, function_type: PhantomData};
    pub const HATCH_EGG: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00613ca6, function_type: PhantomData};
    pub const FINISH_HATCH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00613d24, function_type: PhantomData};
}

// ZTAnimalType class functions
pub mod ztanimaltype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401b40, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004020cd, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x00402260, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00405c1a, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0040cbce, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00411929, function_type: PhantomData};
    pub const GET_TYPE_FROM_ID: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x00413e89, function_type: PhantomData};
    pub const LOAD_BSFUNCTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0043cd37, function_type: PhantomData};
    pub const GET_CATEGORY_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00446c46, function_type: PhantomData};
    pub const GET_SPECIES_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00446c8c, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00453d41, function_type: PhantomData};
    pub const GET_MAX_WATER_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00493c5c, function_type: PhantomData};
    pub const GET_MIN_WATER_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00493d79, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a35aa, function_type: PhantomData};
    pub const GET_FAST_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a530b, function_type: PhantomData};
    pub const LOAD_ANIMATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b511d, function_type: PhantomData};
    pub const LOAD_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b6381, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004b6436, function_type: PhantomData};
    pub const SET_IDLE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b6456, function_type: PhantomData};
    pub const LOAD_AIPREFS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b647c, function_type: PhantomData};
    pub const SET_IDLE_ANIMATION_BOX: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b64a4, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL_BOX: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b64cf, function_type: PhantomData};
    pub const SET_IDLE_ANIMATION_EGG: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b64eb, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b6500, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004b659e, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32> = FunctionDef{address: 0x004b6c51, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL_EGG: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b8fd4, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x004be6ff, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x004bece3, function_type: PhantomData};
    pub const RESOLVE_USER_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c4482, function_type: PhantomData};
    pub const GET_RANDOM_TYPE_ID: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x004f60f5, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00500be5, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00500cc5, function_type: PhantomData};
    pub const GET_SUITABILITY_ATTRIB1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0058ca7b, function_type: PhantomData};
    pub const GET_SUITABILITY_ATTRIB2: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0058cae1, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x0059ac90, function_type: PhantomData};
}

// ZTApp class functions
pub mod ztapp {
    use super::*;

    pub const GET_APP: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004010c7, function_type: PhantomData};
    pub const REDRAW_SCREEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00419312, function_type: PhantomData};
    pub const UPDATE_UI: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00419d8c, function_type: PhantomData};
    pub const DO_EACH_LOOP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041a6cc, function_type: PhantomData};
    pub const UPDATE_SIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041a6d1, function_type: PhantomData};
    pub const GET_SCREEN_CENTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0043f30d, function_type: PhantomData};
    pub const HANDLE_MESSAGES: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x00441880, function_type: PhantomData};
    pub const GET_WORLD_MGR: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00446429, function_type: PhantomData};
    pub const HANDLE_CHAR2: FunctionDef<unsafe extern "cdecl" fn(u32) -> u32> = FunctionDef{address: 0x0046bdd6, function_type: PhantomData};
    pub const HANDLE_MESSAGES_TAIL_0X4B2B70: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x004b2b70, function_type: PhantomData};
    pub const INIT_INSTANCE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i8) -> u32> = FunctionDef{address: 0x004bc17f, function_type: PhantomData};
    pub const RESTART_GRAPHICS_MGR: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x004caa0f, function_type: PhantomData};
    pub const RELOAD_UI: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004d5a49, function_type: PhantomData};
    pub const TOGGLE_FULLSCREEN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004d5c7f, function_type: PhantomData};
    pub const FORCE_REDRAW_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d5dfe, function_type: PhantomData};
    pub const RESIZE_APP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x004d6dce, function_type: PhantomData};
    pub const FORCE_REDRAW_1: FunctionDef<unsafe extern "stdcall" fn(u32, u32)> = FunctionDef{address: 0x004d6f85, function_type: PhantomData};
    pub const HANDLE_KEY_DOWN: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x004f0b72, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00501303, function_type: PhantomData};
    pub const GET_AI: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00514ae1, function_type: PhantomData};
    pub const TOGGLE_ENTITY_VISIBILITY: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0052df81, function_type: PhantomData};
    pub const GET_NEXT_SCREENSHOT_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32)> = FunctionDef{address: 0x005330cd, function_type: PhantomData};
    pub const DO_EULA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x00536e86, function_type: PhantomData};
    pub const LOAD_TYPEDATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0053768a, function_type: PhantomData};
    pub const TOGGLE_CURSORS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0060442d, function_type: PhantomData};
    pub const GET_UPDATE_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00604480, function_type: PhantomData};
    pub const GET_WORLD: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006206bc, function_type: PhantomData};
    pub const GET_GAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006206c2, function_type: PhantomData};
    pub const GET_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006206c8, function_type: PhantomData};
    pub const GET_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006206ce, function_type: PhantomData};
}

// ZTAssignHabitatMode class functions
pub mod ztassignhabitatmode {
    use super::*;

    pub const ACTIVATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00471cd7, function_type: PhantomData};
    pub const CHECK_MOUSE_OVER_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00471d52, function_type: PhantomData};
    pub const CANCEL_CURRENT_OPERATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00471f20, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00471f3a, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00472061, function_type: PhantomData};
    pub const CHECK_MOUSE_OVER_ENTITY_TAIL_0X5E60CE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005e60ce, function_type: PhantomData};
    pub const NULLSUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00619472, function_type: PhantomData};
}

// ZTAward class functions
pub mod ztaward {
    use super::*;

    pub const FN_0X4BDF14: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x004bdf14, function_type: PhantomData};
}

// ZTAwardMgr class functions
pub mod ztawardmgr {
    use super::*;

    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0047a064, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005141e1, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "fastcall" fn(u32)> = FunctionDef{address: 0x00571460, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058686b, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00594093, function_type: PhantomData};
    pub const GET_AWARD: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x005a12ec, function_type: PhantomData};
    pub const ADD_AWARD: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005a13ed, function_type: PhantomData};
}

// ZTBuilding class functions
pub mod ztbuilding {
    use super::*;

    pub const USER_DATA_CHANGED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00412513, function_type: PhantomData};
    pub const FORCE_DEAD_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004174dd, function_type: PhantomData};
    pub const MIGHT_START_AMBIENT_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041e3f8, function_type: PhantomData};
    pub const GET_CURRENT_UPGRADE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00423497, function_type: PhantomData};
    pub const HAS_OPEN_SLOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00429330, function_type: PhantomData};
    pub const GX_POS_FROM_XYPOS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0042a10c, function_type: PhantomData};
    pub const GET_VALID_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x0042aad5, function_type: PhantomData};
    pub const IS_VALID_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3, i32) -> u32> = FunctionDef{address: 0x0042ab29, function_type: PhantomData};
    pub const CAN_ADD_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x0042ac87, function_type: PhantomData};
    pub const GX_POS_FROM_XYPOS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32) -> *const u32> = FunctionDef{address: 0x0042afd4, function_type: PhantomData};
    pub const GET_SLOT_ENTRANCES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x0042b101, function_type: PhantomData};
    pub const GET_VALID_ENTRANCE_FOR_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x0042b350, function_type: PhantomData};
    pub const FIND_NEAREST_OPEN_SLOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32, u32) -> u32> = FunctionDef{address: 0x0042c02b, function_type: PhantomData};
    pub const MIGHT_START_USE_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042cc1a, function_type: PhantomData};
    pub const ADD_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x0042ce0a, function_type: PhantomData};
    pub const MIGHT_START_USE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042d01c, function_type: PhantomData};
    pub const REMOVE_ITEMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u8> = FunctionDef{address: 0x0042d181, function_type: PhantomData};
    pub const BUY_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x0042d1e2, function_type: PhantomData};
    pub const REMOVE_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i8) -> u32> = FunctionDef{address: 0x0042d858, function_type: PhantomData};
    pub const YANK_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32) -> u32> = FunctionDef{address: 0x0042da64, function_type: PhantomData};
    pub const MIGHT_START_IDLE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042dc52, function_type: PhantomData};
    pub const GET_CHILD_CHANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0042dd07, function_type: PhantomData};
    pub const DO_CHANGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0042dd23, function_type: PhantomData};
    pub const GET_ADULT_CHANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0042dda7, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00433aaf, function_type: PhantomData};
    pub const GET_AIINFO_ON: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00433b0e, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434c4b, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00434cca, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434d14, function_type: PhantomData};
    pub const UPDATE_RANDOM_USE_TIMER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00434d2a, function_type: PhantomData};
    pub const IS_ANIMAL_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x00446c9a, function_type: PhantomData};
    pub const RESET_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00450dbf, function_type: PhantomData};
    pub const RESET_CONSTRUCTION_DATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00450edd, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00450f17, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00451152, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0045158c, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0045184a, function_type: PhantomData};
    pub const SET_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x00474ef2, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00477147, function_type: PhantomData};
    pub const ENTER_NEW_MONTH: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004842b7, function_type: PhantomData};
    pub const ADD_MEMBER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0048cd9b, function_type: PhantomData};
    pub const PLAY_USE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a067b, function_type: PhantomData};
    pub const RECEIVE_INCOME: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004a2e96, function_type: PhantomData};
    pub const GET_SLOT_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x004a705e, function_type: PhantomData};
    pub const EXIT_VIA_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> u8> = FunctionDef{address: 0x004a75bb, function_type: PhantomData};
    pub const DRAW_UNDERWATER_SECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x004a7972, function_type: PhantomData};
    pub const INIT_RANDOM_USE_TIMER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ab763, function_type: PhantomData};
    pub const MIGHT_STOP_AMBIENT_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b0bca, function_type: PhantomData};
    pub const DROP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e5282, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e530d, function_type: PhantomData};
    pub const CHECK_USER: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32) -> u32> = FunctionDef{address: 0x004f9b0b, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9e36, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004f9f1d, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0050023a, function_type: PhantomData};
    pub const CALCULATE_RELEVANT_WATER_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005938c7, function_type: PhantomData};
    pub const CALCULATE_WATER_CAPACITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059398a, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x00593fd3, function_type: PhantomData};
    pub const GET_NUM_RETURN_MOVES: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> u32> = FunctionDef{address: 0x00596fb4, function_type: PhantomData};
    pub const GET_RETURN_BS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x00597028, function_type: PhantomData};
    pub const REMOVE_USER_IF_PRESENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x0059be7b, function_type: PhantomData};
    pub const GET_FUN_GIFT_IF_AVAILABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> u32> = FunctionDef{address: 0x0059cd02, function_type: PhantomData};
    pub const SEND_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x0059dfc7, function_type: PhantomData};
    pub const GET_UPKEEP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0059e17c, function_type: PhantomData};
    pub const REMOVE_MEMBER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005a08ac, function_type: PhantomData};
    pub const GET_SLOT_DRAW_LOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i32) -> *const u32> = FunctionDef{address: 0x005a954d, function_type: PhantomData};
    pub const GET_SLOT_FACING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x005ad288, function_type: PhantomData};
    pub const GET_SLOT_LOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x005ad347, function_type: PhantomData};
    pub const GET_SLOT_HAS_DRAW_SLOTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x005ad441, function_type: PhantomData};
    pub const REMOVE_ALL_USERS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae745, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x00611764, function_type: PhantomData};
    pub const YANK_USER_IF_PRESENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00611a98, function_type: PhantomData};
    pub const USE_UPGRADE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> bool> = FunctionDef{address: 0x00611b9f, function_type: PhantomData};
    pub const TURN_TO_RUBBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00611bd6, function_type: PhantomData};
    pub const EMPTY_GRANDSTANDS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x006127b8, function_type: PhantomData};
    pub const GET_TOTAL_USERS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u32> = FunctionDef{address: 0x006174fa, function_type: PhantomData};
    pub const GET_LAST_MONTH_USERS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00617501, function_type: PhantomData};
    pub const GET_THIS_MONTH_USERS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00617508, function_type: PhantomData};
}

// ZTBuildingType class functions
pub mod ztbuildingtype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401f98, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040f856, function_type: PhantomData};
    pub const GET_UPGRADE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0042341c, function_type: PhantomData};
    pub const GET_SLOT_ENTRANCES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x0042b29f, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0045134e, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0045e8f2, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0045ecdf, function_type: PhantomData};
    pub const PUSH_SATISFIER: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x00460f66, function_type: PhantomData};
    pub const GET_SLOT_IS_EXIT_ON_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x004a4a0f, function_type: PhantomData};
    pub const GET_SLOT_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x004a7007, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa4bc, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004bbe6a, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c042c, function_type: PhantomData};
    pub const LOAD_COLOR_REP_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u32) -> bool> = FunctionDef{address: 0x004c195d, function_type: PhantomData};
    pub const RESOLVE_USER_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004c4496, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004f43ca, function_type: PhantomData};
    pub const DESTRUCTOR_BODY_0X504860: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504860, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504984, function_type: PhantomData};
    pub const SLOT_TYPE_SCALAR_DELETING_DESTRUCTOR_0X5049F6: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> u32> = FunctionDef{address: 0x005049f6, function_type: PhantomData};
    pub const ADD_UPGRADE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i8, i32, i32, i32)> = FunctionDef{address: 0x0058ff14, function_type: PhantomData};
    pub const REMOVE_UPGRADE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0059012d, function_type: PhantomData};
    pub const ADD_UPGRADE_TAIL_0X590413: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u8, u8, u8, u8, u8, u8, u32, u8, u8)> = FunctionDef{address: 0x00590413, function_type: PhantomData};
    pub const GET_SLOT_ORDERING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32) -> i32> = FunctionDef{address: 0x0059fae3, function_type: PhantomData};
    pub const GET_SLOT_DRAW_LOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i32) -> *const u32> = FunctionDef{address: 0x005a94ec, function_type: PhantomData};
    pub const GET_SLOT_LOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x005ad2f1, function_type: PhantomData};
}

// ZTBuildingType__SlotType class functions
pub mod ztbuildingtype_slottype {
    use super::*;

    pub const CAN_ADD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0042ae68, function_type: PhantomData};
    pub const COPY_CTOR_0X45F0B7: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0045f0b7, function_type: PhantomData};
    pub const SLOT_TYPE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004c033b, function_type: PhantomData};
    pub const SLOT_TYPE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c03cb, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X614128: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00614128, function_type: PhantomData};
}

// ZTBuildingUpgrade class functions
pub mod ztbuildingupgrade {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, u32, i32) -> *const u32> = FunctionDef{address: 0x00590166, function_type: PhantomData};
    pub const TAIL_0X5902D1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005902d1, function_type: PhantomData};
}

// ZTBuilding__Slot class functions
pub mod ztbuilding_slot {
    use super::*;

    pub const REMOVE_DRAW_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0042dcd7, function_type: PhantomData};
    pub const CLEAR_DRAW_USERS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00450f08, function_type: PhantomData};
    pub const SLOT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00451fb3, function_type: PhantomData};
    pub const GET_TOP_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004a7412, function_type: PhantomData};
    pub const ADD_DRAW_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32)> = FunctionDef{address: 0x005a93fe, function_type: PhantomData};
    pub const SET_TOP_USER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x005ac37c, function_type: PhantomData};
    pub const SLOT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const c_void> = FunctionDef{address: 0x00612c15, function_type: PhantomData};
}

// ZTBulldozerMode class functions
pub mod ztbulldozermode {
    use super::*;

    pub const CANCEL_DRAG: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x004f94a7, function_type: PhantomData};
    pub const REMOVE_MULTIPLE_ENTITIES_TAIL_0X4FB418: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004fb418, function_type: PhantomData};
    pub const SELECT_TANK_MERGE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00508c23, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x00508f2e, function_type: PhantomData};
    pub const CAN_DELETE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00508f36, function_type: PhantomData};
    pub const CHECK_MOUSE_OVER_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00508fce, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00509071, function_type: PhantomData};
    pub const CHECK_TANK_MERGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i32> = FunctionDef{address: 0x005090b5, function_type: PhantomData};
    pub const SET_HIGHLIGHTED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00509144, function_type: PhantomData};
    pub const REMOVE_MULTIPLE_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8, u32)> = FunctionDef{address: 0x005092f4, function_type: PhantomData};
    pub const HIGHLIGHT_MULTI_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00509605, function_type: PhantomData};
    pub const ACTIVATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00509735, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x005097db, function_type: PhantomData};
    pub const CANCEL_CURRENT_OPERATION: FunctionDef<unsafe extern "fastcall" fn(bool, bool, u32)> = FunctionDef{address: 0x00509870, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "fastcall" fn(u32, u32, i32, i32, u32) -> u32> = FunctionDef{address: 0x0050989a, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00509a31, function_type: PhantomData};
    pub const REMOVE_LEFTOVER_FENCES: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0050bd6d, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00520609, function_type: PhantomData};
}

// ZTCheat class functions
pub mod ztcheat {
    use super::*;

    pub const ENTITY_REMOVED: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0041e1fd, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00435282, function_type: PhantomData};
    pub const RENAME_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const i32, u32, *const u8)> = FunctionDef{address: 0x0044940b, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> bool> = FunctionDef{address: 0x0047a10c, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c6a3e, function_type: PhantomData};
    pub const GUEST_ENTERS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f7ebe, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00514554, function_type: PhantomData};
    pub const YOU_GET: FunctionDef<unsafe extern "cdecl" fn(i32, bool)> = FunctionDef{address: 0x00591325, function_type: PhantomData};
    pub const START_OF_GAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00591426, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32) -> bool> = FunctionDef{address: 0x00594197, function_type: PhantomData};
    pub const RENAME_EXHIBIT: FunctionDef<unsafe extern "cdecl" fn(u32, u32, *const i8)> = FunctionDef{address: 0x005aee66, function_type: PhantomData};
}

// ZTEcon class functions
pub mod ztecon {
    use super::*;

    pub const CAN_AFFORD: FunctionDef<unsafe extern "thiscall" fn(*const c_void, f32) -> bool> = FunctionDef{address: 0x004fb08c, function_type: PhantomData};
}

// ZTFence class functions
pub mod ztfence {
    use super::*;

    pub const SET_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u32)> = FunctionDef{address: 0x00416ee8, function_type: PhantomData};
    pub const GET_ESTHETIC_BONUS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x0041fb50, function_type: PhantomData};
    pub const CLOSE_GATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004268da, function_type: PhantomData};
    pub const OPEN_GATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00426948, function_type: PhantomData};
    pub const UPDATE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434ad7, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00434b1d, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00443f37, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00443f57, function_type: PhantomData};
    pub const IS_WORTH_FIXING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004498d7, function_type: PhantomData};
    pub const DIRTY_HABITAT_ESCAPABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00449ab4, function_type: PhantomData};
    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00449fb2, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0044cb57, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0044ff2d, function_type: PhantomData};
    pub const MAKE_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046600c, function_type: PhantomData};
    pub const JUMP_TILE_EDGE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046723b, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00477e25, function_type: PhantomData};
    pub const GET_DOES_NOT_DETERIORATE: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> bool> = FunctionDef{address: 0x0048578e, function_type: PhantomData};
    pub const CAN_DETERIORATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004857b9, function_type: PhantomData};
    pub const SET_BROKEN: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004858a4, function_type: PhantomData};
    pub const MORPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x0048676c, function_type: PhantomData};
    pub const HAS_EDGE_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x0048f043, function_type: PhantomData};
    pub const GET_MWTILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const c_void> = FunctionDef{address: 0x0049e3e2, function_type: PhantomData};
    pub const IS_ELECTRIFIED: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004a44a0, function_type: PhantomData};
    pub const MAKE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f93da, function_type: PhantomData};
    pub const GET_SELL_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x004f945b, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004ffd6e, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x00594060, function_type: PhantomData};
    pub const GET_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005997fa, function_type: PhantomData};
    pub const SET_HEALTHY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b391c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x005b3a04, function_type: PhantomData};
    pub const GET_DETERIORATION: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x00606787, function_type: PhantomData};
}

// ZTFenceType class functions
pub mod ztfencetype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401f9e, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040f80a, function_type: PhantomData};
    pub const GET_CLOSE_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x004268b7, function_type: PhantomData};
    pub const GET_OPEN_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x004269b5, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x004606f3, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa47b, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004bb6f6, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004bb822, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> bool> = FunctionDef{address: 0x004bb8ed, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004bbda5, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x004bf505, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050118e, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504be8, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x005b3a44, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x005b3a55, function_type: PhantomData};
}

// ZTFood class functions
pub mod ztfood {
    use super::*;

    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004f9f46, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9f64, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x004fd1be, function_type: PhantomData};
    pub const CHANGED_FOOD_VALUE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fd3c1, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fd3d4, function_type: PhantomData};
    pub const GET_FULLNESS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004fd494, function_type: PhantomData};
    pub const SET_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x004fd512, function_type: PhantomData};
}

// ZTFoodType class functions
pub mod ztfoodtype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401fa4, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040feca, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x004653d6, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x00465634, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "cdecl" fn(i32) -> *const u32> = FunctionDef{address: 0x0048f7ca, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa361, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c2461, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c2473, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x004fd1de, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504c06, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504c24, function_type: PhantomData};
    pub const GET_FOOD_TYPE: FunctionDef<unsafe extern "cdecl" fn(i32) -> *const u32> = FunctionDef{address: 0x005080ee, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x0059aef5, function_type: PhantomData};
}

// ZTGameMgr class functions
pub mod ztgamemgr {
    use super::*;

    pub const GET_DATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const FILETIME) -> *const FILETIME> = FunctionDef{address: 0x0040e7e0, function_type: PhantomData};
    pub const ADD_CASH: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0040f018, function_type: PhantomData};
    pub const IS_REAL_WORLD_DATE: FunctionDef<unsafe extern "stdcall" fn(i32, u32) -> u32> = FunctionDef{address: 0x00412c22, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041a154, function_type: PhantomData};
    pub const SUBTRACT_CASH: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32, bool)> = FunctionDef{address: 0x0041ef68, function_type: PhantomData};
    pub const HOURS_AGO: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32) -> u64> = FunctionDef{address: 0x0041f075, function_type: PhantomData};
    pub const TIME_AGO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const FILETIME, FILETIME) -> *const FILETIME> = FunctionDef{address: 0x0042620a, function_type: PhantomData};
    pub const UPDATE_SIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435055, function_type: PhantomData};
    pub const ANIMAL_TIME_AGO: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32) -> u64> = FunctionDef{address: 0x00467a14, function_type: PhantomData};
    pub const PEOPLE_TIME_AGO: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32) -> i8> = FunctionDef{address: 0x0046a791, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047acc5, function_type: PhantomData};
    pub const START_MENU_MUSIC_FADE_0: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x00485dd5, function_type: PhantomData};
    pub const REMOVED_ZOO_DOO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004a2c98, function_type: PhantomData};
    pub const START_MENU_MUSIC: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x004bded9, function_type: PhantomData};
    pub const START_MENU_MUSIC_FADE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c9d67, function_type: PhantomData};
    pub const START_MENU_MUSIC_FADE_2: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x004ca2fb, function_type: PhantomData};
    pub const START_MENU_MUSIC_FADE_3: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004ca478, function_type: PhantomData};
    pub const START_MENU_MUSIC_FADE_4: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004cc59d, function_type: PhantomData};
    pub const GOTO_START: FunctionDef<unsafe extern "cdecl" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32) -> u32> = FunctionDef{address: 0x004cc5b0, function_type: PhantomData};
    pub const IS_GAME_DATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> bool> = FunctionDef{address: 0x004f5f7a, function_type: PhantomData};
    pub const STOP: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004fa123, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504dd8, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504e4c, function_type: PhantomData};
    pub const INIT_MENU_MUSIC: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x00521e18, function_type: PhantomData};
    pub const SET_NEW_GAME_DEFAULTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x0058f39c, function_type: PhantomData};
    pub const OVERRIDE_NEW_GAME_DEFAULTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00591a40, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00592283, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x005948c6, function_type: PhantomData};
    pub const ADD_DONATION_0X6089E8: FunctionDef<unsafe extern "thiscall" fn(*const c_void, f32)> = FunctionDef{address: 0x006089e8, function_type: PhantomData};
}

// ZTGameMgr::MenuMusicHandler class functions
pub mod ztgamemgr_menumusichandler {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041a13a, function_type: PhantomData};
    pub const MENU_MUSIC_HANDLER_0: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x00504e27, function_type: PhantomData};
    pub const START_PLAY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00522014, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32) -> u32> = FunctionDef{address: 0x0052205e, function_type: PhantomData};
    pub const MENU_MUSIC_HANDLER_1: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00527cd1, function_type: PhantomData};
    pub const START_FADE: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x00592570, function_type: PhantomData};
}

// ZTGoalAvoid class functions
pub mod ztgoalavoid {
    use super::*;

    pub const EXIT_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00431834, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043eb4f, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004a4dfd, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a5471, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a5502, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a557f, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a585f, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x0061ae0d, function_type: PhantomData};
}

// ZTGoalBagDoo class functions
pub mod ztgoalbagdoo {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d958, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0050d9b1, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0050e193, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0050e211, function_type: PhantomData};
    pub const REMOVE_ZOODOO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0050e392, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050e3ef, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050e4a2, function_type: PhantomData};
}

// ZTGoalBuilding class functions
pub mod ztgoalbuilding {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004124c6, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042a49b, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a8162, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a830c, function_type: PhantomData};
}

// ZTGoalBuildingDo class functions
pub mod ztgoalbuildingdo {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042a1d5, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a1db, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a2b0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042a50f, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042aa41, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a8201, function_type: PhantomData};
}

// ZTGoalBuildingEnter class functions
pub mod ztgoalbuildingenter {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042a4d5, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042a783, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a789, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a7cf, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0042c7ca, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0042cc04, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042cd39, function_type: PhantomData};
}

// ZTGoalBuildingEntrance class functions
pub mod ztgoalbuildingentrance {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004124b1, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042a0a5, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a0ab, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042c836, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042c8af, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a826d, function_type: PhantomData};
}

// ZTGoalBuildingExit class functions
pub mod ztgoalbuildingexit {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042a549, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042a849, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a84f, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042a899, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0042a8f0, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042dddf, function_type: PhantomData};
}

// ZTGoalBuildingReturn class functions
pub mod ztgoalbuildingreturn {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00596fef, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059fe03, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059fe50, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059fe56, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005a058e, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a05c8, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005acdba, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061abef, function_type: PhantomData};
}

// ZTGoalCaptureAnimal class functions
pub mod ztgoalcaptureanimal {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050cf14, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0050cf55, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050d3a6, function_type: PhantomData};
    pub const ABORT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d429, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d434, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0050d5dc, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0050d62b, function_type: PhantomData};
}

// ZTGoalChase class functions
pub mod ztgoalchase {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a4c06, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a4c0c, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a4d6c, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004a4d98, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a4da2, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a4dd2, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a4e37, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a4ef2, function_type: PhantomData};
    pub const F_CAUGHT: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x004a6043, function_type: PhantomData};
    pub const DONE_CAUGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0050e4e8, function_type: PhantomData};
}

// ZTGoalChaseAnimal class functions
pub mod ztgoalchaseanimal {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050cffd, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0050d059, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d05f, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050d360, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0050d6f4, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050db25, function_type: PhantomData};
}

// ZTGoalCleanDirt class functions
pub mod ztgoalcleandirt {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00412603, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00412623, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00412629, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00426a95, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00426adb, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a2963, function_type: PhantomData};
}

// ZTGoalCleanTank class functions
pub mod ztgoalcleantank {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0047f828, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0048abc2, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058a82d, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059658a, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005965c6, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005965cc, function_type: PhantomData};
}

// ZTGoalCleaningDirt class functions
pub mod ztgoalcleaningdirt {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004269d8, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004269de, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00426a4f, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0042f860, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0042f8cb, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a2dc5, function_type: PhantomData};
}

// ZTGoalCleaningTank class functions
pub mod ztgoalcleaningtank {
    use super::*;

    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0047f64a, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0047f6ab, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0058a7ab, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059619e, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005961de, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005961e4, function_type: PhantomData};
}

// ZTGoalConductShow class functions
pub mod ztgoalconductshow {
    use super::*;

    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058d068, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059f963, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059f99f, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005a3168, function_type: PhantomData};
    pub const ABORT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a8532, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005aa181, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005aa24d, function_type: PhantomData};
}

// ZTGoalDrinkWater class functions
pub mod ztgoaldrinkwater {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004232bc, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042655e, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00426582, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004265a0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004266a6, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a0b53, function_type: PhantomData};
}

// ZTGoalEat class functions
pub mod ztgoaleat {
    use super::*;

    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052dbfe, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0059d3ac, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0059d3e6, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059d479, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059d57a, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059d580, function_type: PhantomData};
}

// ZTGoalEatStanding class functions
pub mod ztgoaleatstanding {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0052d94f, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d955, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0052d967, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d9b8, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0052dc85, function_type: PhantomData};
}

// ZTGoalEatingStanding class functions
pub mod ztgoaleatingstanding {
    use super::*;

    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00441290, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d9c4, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0052da00, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0052da06, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0052dd30, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0052de0e, function_type: PhantomData};
}

// ZTGoalEmptyTrash class functions
pub mod ztgoalemptytrash {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0048b3f2, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0048b4d1, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0052d230, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d276, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0052d2b2, function_type: PhantomData};
    pub const REMOVE_TRASH_FROM_CAN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059bdc1, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059be1c, function_type: PhantomData};
}

// ZTGoalFactory class functions
pub mod ztgoalfactory {
    use super::*;

    pub const CREATE_SUB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413a23, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413acd, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050290b, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00502915, function_type: PhantomData};
}

// ZTGoalFixFence class functions
pub mod ztgoalfixfence {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a2370, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a23ac, function_type: PhantomData};
    pub const IS_FENCE_TO_FIX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0059a1f0, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059a2ca, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0059a3d5, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0059a440, function_type: PhantomData};
    pub const FIX_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059a51d, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059a596, function_type: PhantomData};
}

// ZTGoalFixFilter class functions
pub mod ztgoalfixfilter {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a23c0, function_type: PhantomData};
    pub const FIX_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00595cde, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00595d17, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00595dbb, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00595e11, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00595f06, function_type: PhantomData};
}

// ZTGoalGawk class functions
pub mod ztgoalgawk {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00423214, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042321a, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042325d, function_type: PhantomData};
    pub const DO_MIMIC: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00425a15, function_type: PhantomData};
    pub const DO_TAP_WALL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00425a85, function_type: PhantomData};
    pub const DO_TEST_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00425af4, function_type: PhantomData};
    pub const CHECK_MIMIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x00425b6d, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004261cf, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0042e527, function_type: PhantomData};
    pub const ENTERED_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042e8ce, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042e9f9, function_type: PhantomData};
    pub const LEFT_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042ea14, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a837b, function_type: PhantomData};
}

// ZTGoalGoToFence class functions
pub mod ztgoalgotofence {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049e331, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049e39c, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a79f0, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a7a14, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a7a1a, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059a2b6, function_type: PhantomData};
    pub const FIND_FENCE_TO_FIX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const bool) -> *const u32> = FunctionDef{address: 0x0061ae12, function_type: PhantomData};
}

// ZTGoalGoToFilter class functions
pub mod ztgoalgotofilter {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005958b4, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0059591f, function_type: PhantomData};
    pub const FIND_TILE_NEAR_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i32> = FunctionDef{address: 0x00595965, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00596000, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae320, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae33e, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005ae362, function_type: PhantomData};
}

// ZTGoalGoToShow class functions
pub mod ztgoalgotoshow {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a2e9e, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a307d, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a3083, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005a3104, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a3846, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005a3c4f, function_type: PhantomData};
}

// ZTGoalGuestHabitat class functions
pub mod ztgoalguesthabitat {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00413ed7, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004260f5, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042612f, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00436800, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043aa96, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043aab4, function_type: PhantomData};
}

// ZTGoalGuestVA class functions
pub mod ztgoalguestva {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0058ce66, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058ce6c, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058d0cf, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0058d276, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0058d2e2, function_type: PhantomData};
}

// ZTGoalGuideDuties class functions
pub mod ztgoalguideduties {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0058a858, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058a85e, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0058aa40, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0058ab6c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0058ac9c, function_type: PhantomData};
}

// ZTGoalGuideVA class functions
pub mod ztgoalguideva {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0058a9ad, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0058ab32, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058ad88, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058cf00, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058cf31, function_type: PhantomData};
}

// ZTGoalHabitatDuties class functions
pub mod ztgoalhabitatduties {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00423fda, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00423fe0, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042400a, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049e97b, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049ebe7, function_type: PhantomData};
    pub const NEED_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0049eed6, function_type: PhantomData};
    pub const NEED_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32) -> bool> = FunctionDef{address: 0x0049efa6, function_type: PhantomData};
    pub const NEED_HEAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0049f1fe, function_type: PhantomData};
    pub const NEED_CLEAN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0049f22b, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049f26e, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049f3ca, function_type: PhantomData};
}

// ZTGoalHealAnimal class functions
pub mod ztgoalhealanimal {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00438481, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00470010, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0047018c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0047045a, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00508b3c, function_type: PhantomData};
}

// ZTGoalHealingAnimal class functions
pub mod ztgoalhealinganimal {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046ff99, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0047000a, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0047002e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00470121, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00470261, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00508b86, function_type: PhantomData};
}

// ZTGoalHeliBase class functions
pub mod ztgoalhelibase {
    use super::*;

    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048d3e1, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x004a0826, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a0830, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004e5598, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050687c, function_type: PhantomData};
}

// ZTGoalHeliEnter class functions
pub mod ztgoalhelienter {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a479a, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a47f3, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x005a483d, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005a4847, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005a491d, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005a4a45, function_type: PhantomData};
}

// ZTGoalHeliExit class functions
pub mod ztgoalheliexit {
    use super::*;

    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x0048c00b, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0048c015, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048c045, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048c081, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048c4d1, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0048d3ed, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0048d4f2, function_type: PhantomData};
}

// ZTGoalHeliReturn class functions
pub mod ztgoalhelireturn {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a4556, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a4577, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005a45f0, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005a4709, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a47e7, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x005a4ad6, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005a4ae0, function_type: PhantomData};
}

// ZTGoalKeeperFood class functions
pub mod ztgoalkeeperfood {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042773f, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00438496, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043849c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049fade, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a8ec4, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fd66a, function_type: PhantomData};
}

// ZTGoalKeeperHabitat class functions
pub mod ztgoalkeeperhabitat {
    use super::*;

    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00423f57, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00423f75, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0044091a, function_type: PhantomData};
    pub const GET_NEEDIEST_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x0049d7c7, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049f644, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a8811, function_type: PhantomData};
    pub const CHECK_HABITAT_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x004e85e8, function_type: PhantomData};
}

// ZTGoalLadderBaseInside class functions
pub mod ztgoalladderbaseinside {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049954b, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049957b, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00499581, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049a37c, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a3f3, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049a640, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049a6ab, function_type: PhantomData};
}

// ZTGoalLadderBaseOutside class functions
pub mod ztgoalladderbaseoutside {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049aacf, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049aae4, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049aaea, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049abfe, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049acd8, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049ad06, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049addc, function_type: PhantomData};
}

// ZTGoalLadderDownInside class functions
pub mod ztgoalladderdowninside {
    use super::*;

    pub const ABORT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b282, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b5e0, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049b62f, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b635, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049b64f, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b6ec, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049b700, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049b88c, function_type: PhantomData};
}

// ZTGoalLadderDownOutside class functions
pub mod ztgoalladderdownoutside {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a1a3, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049a20a, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a210, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049a46c, function_type: PhantomData};
    pub const ABORT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a4b2, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a57a, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049a8ca, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049a944, function_type: PhantomData};
}

// ZTGoalLadderUpInside class functions
pub mod ztgoalladderupinside {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b2a9, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049b2fc, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b302, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049b31a, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b3b7, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049b3f7, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049b575, function_type: PhantomData};
}

// ZTGoalLadderUpOutside class functions
pub mod ztgoalladderupoutside {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00499fe6, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049a04d, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a053, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049ad94, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049ae22, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049b001, function_type: PhantomData};
    pub const ABORT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b047, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b119, function_type: PhantomData};
}

// ZTGoalLeave class functions
pub mod ztgoalleave {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004233c4, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004233e4, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004233ea, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a6758, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a67eb, function_type: PhantomData};
    pub const FIND_EXIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a6889, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004fa2e4, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fa85d, function_type: PhantomData};
}

// ZTGoalMaintDuties class functions
pub mod ztgoalmaintduties {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> i32> = FunctionDef{address: 0x00439cca, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x00439cd0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, u8) -> *const i32> = FunctionDef{address: 0x004a958f, function_type: PhantomData};
    pub const SET_GOAL_TO_RANDOM: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x004a95cc, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, i32) -> *const i32> = FunctionDef{address: 0x004a964c, function_type: PhantomData};
}

// ZTGoalOtherFood class functions
pub mod ztgoalotherfood {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a0bbf, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0061ad92, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0061adde, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061ade4, function_type: PhantomData};
}

// ZTGoalPreattack class functions
pub mod ztgoalpreattack {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0061b25b, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0061b2a7, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061b2ad, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061b2d6, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061b4c6, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061b5d9, function_type: PhantomData};
}

// ZTGoalPutFood class functions
pub mod ztgoalputfood {
    use super::*;

    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004993b9, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005082e5, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00508350, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00508396, function_type: PhantomData};
}

// ZTGoalPuttingFood class functions
pub mod ztgoalputtingfood {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00435d3f, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048f624, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049959d, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00499623, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00508448, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005084b3, function_type: PhantomData};
}

// ZTGoalRetrieveAnimal class functions
pub mod ztgoalretrieveanimal {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004a13a6, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d2d8, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0050d33f, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d345, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0050dc0d, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050df5d, function_type: PhantomData};
}

// ZTGoalReturnFromShow class functions
pub mod ztgoalreturnfromshow {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a2f1f, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a2f25, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005a36d1, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a370b, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005a8457, function_type: PhantomData};
}

// ZTGoalScenery class functions
pub mod ztgoalscenery {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0044069e, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004406a4, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0044121c, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a6d59, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a851b, function_type: PhantomData};
}

// ZTGoalSceneryDo class functions
pub mod ztgoalscenerydo {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044118f, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00441216, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00441256, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a6bbd, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a6d68, function_type: PhantomData};
    pub const GET_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a6d84, function_type: PhantomData};
}

// ZTGoalSick class functions
pub mod ztgoalsick {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005b05a4, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005b05de, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b05e4, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0621, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005b0635, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005b06c2, function_type: PhantomData};
}

// ZTGoalSite class functions
pub mod ztgoalsite {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00422886, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004281be, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004281f7, function_type: PhantomData};
    pub const SET_SITE_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004282e1, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00440fb9, function_type: PhantomData};
}

// ZTGoalSurfaceBreath class functions
pub mod ztgoalsurfacebreath {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00498cad, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00498ce7, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00498cf5, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004e89e1, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004e8a31, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e8ac4, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00506bf8, function_type: PhantomData};
}

// ZTGoalSweepTrash class functions
pub mod ztgoalsweeptrash {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0052cfd2, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d018, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0052d054, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0052d609, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0052d6f1, function_type: PhantomData};
    pub const REMOVE_TRASH_FROM_GROUND: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0052d76a, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d8e8, function_type: PhantomData};
}

// ZTGoalTankEnter class functions
pub mod ztgoaltankenter {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049939c, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0049946a, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049ac0a, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049ac9d, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049afc7, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049b087, function_type: PhantomData};
}

// ZTGoalTankExit class functions
pub mod ztgoaltankexit {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004994bd, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004994c3, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0049a432, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049a4ec, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0049a5ad, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0049a7ae, function_type: PhantomData};
}

// ZTGoalTargetBuilding class functions
pub mod ztgoaltargetbuilding {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0061ac58, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0061aca4, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061acaa, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061acd3, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061ad83, function_type: PhantomData};
}

// ZTGoalTranqAnimal class functions
pub mod ztgoaltranqanimal {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050da26, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0050da62, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0050da68, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050dad3, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050dd6e, function_type: PhantomData};
}

// ZTGoalTrashCan class functions
pub mod ztgoaltrashcan {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00427177, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042717d, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004271a1, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0052d0a0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const c_void> = FunctionDef{address: 0x0052d1c3, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d209, function_type: PhantomData};
    pub const FIND_NEAREST_TRASH_CAN: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i8, *const i32) -> bool> = FunctionDef{address: 0x0061b146, function_type: PhantomData};
}

// ZTGoalTrashPile class functions
pub mod ztgoaltrashpile {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052cef4, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0052cf85, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052cfa0, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0052d05a, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0052d30c, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0052d5f5, function_type: PhantomData};
}

// ZTGoalTrickFood class functions
pub mod ztgoaltrickfood {
    use super::*;

    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a25c7, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a25cd, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005a6c78, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a6cb2, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005a72d9, function_type: PhantomData};
}

// ZTGoalWaterDrown class functions
pub mod ztgoalwaterdrown {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x0061a68a, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0061a6d6, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0061a6dc, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061a705, function_type: PhantomData};
    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061ab50, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061abb2, function_type: PhantomData};
}

// ZTGoalWaterRecover class functions
pub mod ztgoalwaterrecover {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a5ccc, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a5d03, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a5d09, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005a5d2b, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a5d73, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x005a5f69, function_type: PhantomData};
}

// ZTGoalZooDoo class functions
pub mod ztgoalzoodoo {
    use super::*;

    pub const CHECK_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a25df, function_type: PhantomData};
    pub const GET_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a2746, function_type: PhantomData};
    pub const DECIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a274c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004a27eb, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004a982b, function_type: PhantomData};
    pub const COMPLETE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050e17f, function_type: PhantomData};
}

// ZTGuest class functions
pub mod ztguest {
    use super::*;

    pub const GET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00410ff9, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00412ba7, function_type: PhantomData};
    pub const F_ROUTINE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x0042201e, function_type: PhantomData};
    pub const DO_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00422498, function_type: PhantomData};
    pub const SET_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0042250a, function_type: PhantomData};
    pub const GET_RANDOM_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00422594, function_type: PhantomData};
    pub const RANDOM_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004225b5, function_type: PhantomData};
    pub const CLEAR_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00422763, function_type: PhantomData};
    pub const SEEN_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0042281c, function_type: PhantomData};
    pub const F_GUEST_THOUGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const i32, *const i32)> = FunctionDef{address: 0x004231c1, function_type: PhantomData};
    pub const GET_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004232f4, function_type: PhantomData};
    pub const F_NUM_ANIMALS: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x0042330b, function_type: PhantomData};
    pub const F_ANIMAL_HAPPY: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> i32> = FunctionDef{address: 0x00423354, function_type: PhantomData};
    pub const F_SICK_ANIMALS: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00425f2e, function_type: PhantomData};
    pub const F_CROWD_DENSITY: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> i64> = FunctionDef{address: 0x00425f6a, function_type: PhantomData};
    pub const F_DIFFERENT_SPECIES: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00426013, function_type: PhantomData};
    pub const FIND_ANIMAL_BY_HAPPINESS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> i32> = FunctionDef{address: 0x00426049, function_type: PhantomData};
    pub const F_TOUR_GUIDE_BONUS: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00426236, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0042789a, function_type: PhantomData};
    pub const GET_NONSEEN_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00427b08, function_type: PhantomData};
    pub const GET_NUM_NONSEEN_SITES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00427c88, function_type: PhantomData};
    pub const GET_NONSEEN_ATTRACTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x00427d5c, function_type: PhantomData};
    pub const GET_NUM_NONSEEN_GAWK_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool) -> i32> = FunctionDef{address: 0x00428039, function_type: PhantomData};
    pub const SEEN_ATTRACTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004285e2, function_type: PhantomData};
    pub const TILE_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x00428f76, function_type: PhantomData};
    pub const PICK_RANDOM_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> bool> = FunctionDef{address: 0x0042909f, function_type: PhantomData};
    pub const PICK_GAWK_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x0042945f, function_type: PhantomData};
    pub const GET_NONSEEN_GAWK_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x0042956e, function_type: PhantomData};
    pub const SET_WATER_RECOVERING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0042a7ed, function_type: PhantomData};
    pub const ADD_CHANGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0042a98f, function_type: PhantomData};
    pub const SET_VISIBLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0042aa0a, function_type: PhantomData};
    pub const DO_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042aa88, function_type: PhantomData};
    pub const CONSUME_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0042d380, function_type: PhantomData};
    pub const REMOVE_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x0042d533, function_type: PhantomData};
    pub const ADD_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32, *const u32, i32) -> bool> = FunctionDef{address: 0x0042d54e, function_type: PhantomData};
    pub const GET_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0042d6aa, function_type: PhantomData};
    pub const GET_NEED_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x0042d74e, function_type: PhantomData};
    pub const GET_GAWK_TIME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042e793, function_type: PhantomData};
    pub const CHECK_PREDATOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x004302ea, function_type: PhantomData};
    pub const FORCE_UIUPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00431722, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00434029, function_type: PhantomData};
    pub const GET_COLOR_REP_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043408c, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0043a62c, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043a698, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043a6e4, function_type: PhantomData};
    pub const LEAVE_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043a7e9, function_type: PhantomData};
    pub const IS_NEED_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3) -> bool> = FunctionDef{address: 0x0043a819, function_type: PhantomData};
    pub const IS_RETURNING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043a837, function_type: PhantomData};
    pub const DIAGONAL_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043a849, function_type: PhantomData};
    pub const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> bool> = FunctionDef{address: 0x0043a85a, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0043a8fb, function_type: PhantomData};
    pub const IS_WATER_TRAVELING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043a9e1, function_type: PhantomData};
    pub const IS_WATER_RECOVERING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043aa0a, function_type: PhantomData};
    pub const DO_CONDITIONALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043ab00, function_type: PhantomData};
    pub const DO_ENVIRONMENT_EFFECT_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043abac, function_type: PhantomData};
    pub const DO_CHASE_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043abf9, function_type: PhantomData};
    pub const DO_LEAVE_ZOO_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043ac4f, function_type: PhantomData};
    pub const DO_BATHROOM_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043acd4, function_type: PhantomData};
    pub const DO_HUNGER_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043ad57, function_type: PhantomData};
    pub const DO_THIRSTY_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043adda, function_type: PhantomData};
    pub const DO_ENERGY_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043ae5d, function_type: PhantomData};
    pub const DO_TRASH_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043aedc, function_type: PhantomData};
    pub const DO_BUY_SOUVENIR_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043af5b, function_type: PhantomData};
    pub const DO_VIEWING_AREA_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043afde, function_type: PhantomData};
    pub const UPDATE_STATUS_VARIABLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043b03a, function_type: PhantomData};
    pub const F_ESTHETIC_BONUS_MEGATILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0043b6c0, function_type: PhantomData};
    pub const F_CROWD_DENSITY_MEGATILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043b7e3, function_type: PhantomData};
    pub const F_STINKY_MEGATILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0043b84a, function_type: PhantomData};
    pub const CHECK_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x0043b8a2, function_type: PhantomData};
    pub const FIND_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043b92e, function_type: PhantomData};
    pub const GET_HABITAT_FROM_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0043ed2c, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00455fa2, function_type: PhantomData};
    pub const GET_HAPPY_PCT: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0046a606, function_type: PhantomData};
    pub const GET_THIRST_PCT: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0046a655, function_type: PhantomData};
    pub const GET_HUNGER_PCT: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0046a6a4, function_type: PhantomData};
    pub const GET_ENERGY_PCT: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0046a6f3, function_type: PhantomData};
    pub const GET_BATHROOM_PCT: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0046a742, function_type: PhantomData};
    pub const DROP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046b6a3, function_type: PhantomData};
    pub const GOTO_NEARBY_NEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0046b7d6, function_type: PhantomData};
    pub const FIND_NEARBY_NEED_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8, *const u32, i32) -> bool> = FunctionDef{address: 0x0046b818, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047873e, function_type: PhantomData};
    pub const TRIGGER_GRANDSTAND_ESCAPE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048e054, function_type: PhantomData};
    pub const SET_RETURN_BUILDING_NAME_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00499266, function_type: PhantomData};
    pub const GET_RETURN_BUILDING_NAME_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004992c3, function_type: PhantomData};
    pub const CHECK_LEAVE_ZOO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a6acc, function_type: PhantomData};
    pub const GET_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a6c50, function_type: PhantomData};
    pub const GET_GAWK_OBJECT_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004a6ebd, function_type: PhantomData};
    pub const ADD_VISITED_SITE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32)> = FunctionDef{address: 0x004a840e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004f5fd5, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x004f6082, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f6372, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f70e4, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004fa44c, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004fa50a, function_type: PhantomData};
    pub const PICK_RANDOM_BUILDING_OF_TYPE: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32)> = FunctionDef{address: 0x004fb995, function_type: PhantomData};
    pub const GET_PATH_AWAY_FROM_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0050d14d, function_type: PhantomData};
    pub const IN_GRANDSTAND: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0050d152, function_type: PhantomData};
    pub const TRIGGER_GRANDSTAND_ESCAPE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0050d264, function_type: PhantomData};
    pub const THROW_TRASH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> u32> = FunctionDef{address: 0x0052da40, function_type: PhantomData};
    pub const DO_ANGRY_PRICE_CHANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00533480, function_type: PhantomData};
    pub const F_NUM_SICK_ANIMALS: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00589693, function_type: PhantomData};
    pub const DO_TOURGUIDE_BONUS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058a8dc, function_type: PhantomData};
    pub const HAS_PRESSING_NEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0058d5eb, function_type: PhantomData};
    pub const FOLLOW_GUIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0058d79e, function_type: PhantomData};
    pub const IS_DOING_SOMETHING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0058d9c0, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x00595219, function_type: PhantomData};
    pub const SET_RETURN_BUILDING_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00596e27, function_type: PhantomData};
    pub const ADD_TRASH: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059d2c9, function_type: PhantomData};
    pub const FIND_TRASH_CAN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x0059d5d3, function_type: PhantomData};
    pub const GET_RETURN_BUILDING_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059fe75, function_type: PhantomData};
    pub const VIEW_NEARBY_EXHIBIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a07bc, function_type: PhantomData};
    pub const SEEN_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x005a2bcd, function_type: PhantomData};
    pub const LEAVING_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a8384, function_type: PhantomData};
    pub const ABORT_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005ad820, function_type: PhantomData};
    pub const FIND_PLACE_TO_SIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x005adfac, function_type: PhantomData};
    pub const RESET_AI: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae78a, function_type: PhantomData};
    pub const F_CROWD_DENSITY_EXIT_0X5E4E6D: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005e4e6d, function_type: PhantomData};
    pub const VF_RETURN0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool) -> u8> = FunctionDef{address: 0x00613156, function_type: PhantomData};
    pub const IS_PRESSING_NEED_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32, *const IVec3) -> bool> = FunctionDef{address: 0x00618f29, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x00619050, function_type: PhantomData};
    pub const START_PUKING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00619110, function_type: PhantomData};
    pub const RUN_SCREAMING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x006191f9, function_type: PhantomData};
    pub const TURN_YELLOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00619215, function_type: PhantomData};
    pub const TURN_RED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061922d, function_type: PhantomData};
    pub const DO_HAPPY_PRICE_CHANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00619245, function_type: PhantomData};
}

// ZTGuestType class functions
pub mod ztguesttype {
    use super::*;

    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040175b, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004020ee, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040fb0d, function_type: PhantomData};
    pub const LOAD_BSFUNCTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x004223d3, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c47dd, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x004c4cb9, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c57d4, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c5802, function_type: PhantomData};
    pub const LOAD_AIPREFS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c597d, function_type: PhantomData};
    pub const LOAD_ANIMATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c59a5, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004cbb9c, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004cbc20, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f6060, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x005213de, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x005216f1, function_type: PhantomData};
}

// ZTGuide class functions
pub mod ztguide {
    use super::*;

    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047987f, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0058952b, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0058954f, function_type: PhantomData};
    pub const DESTRUCTOR_BODY_0X58956D: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0058956d, function_type: PhantomData};
    pub const F_ROUTINE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x0058a929, function_type: PhantomData};
    pub const REMOVE_GUEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0058aab4, function_type: PhantomData};
    pub const F_VAROUTINE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> bool> = FunctionDef{address: 0x0058abff, function_type: PhantomData};
    pub const GET_RANDOM_ASSIGNED_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0058af73, function_type: PhantomData};
    pub const GET_NEEDIEST_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x0058b0a3, function_type: PhantomData};
    pub const RELEASE_GUESTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0058b362, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058ce7e, function_type: PhantomData};
    pub const DO_CONDITIONALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058ceb9, function_type: PhantomData};
    pub const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> bool> = FunctionDef{address: 0x0058cf4e, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0058cfd6, function_type: PhantomData};
    pub const TRIGGER_NEARBY_GUESTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058d349, function_type: PhantomData};
    pub const ADD_GUEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0058dad9, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059b2cf, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0059b3a1, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0059b50b, function_type: PhantomData};
    pub const VF_RETURN0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u8> = FunctionDef{address: 0x0060caa8, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x0061b61d, function_type: PhantomData};
    pub const TILE_FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x0061b639, function_type: PhantomData};
    pub const GET_HAB_FROM_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0061b68a, function_type: PhantomData};
    pub const GET_GOAL_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0061b756, function_type: PhantomData};
    pub const IS_SPEAKING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061b964, function_type: PhantomData};
    pub const CLEAR_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061b9a8, function_type: PhantomData};
}

// ZTGuideType class functions
pub mod ztguidetype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00402100, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x00412647, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x004a9170, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa6f2, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c2fd6, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c3470, function_type: PhantomData};
    pub const LOAD_AIPREFS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c3486, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c3ee2, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> bool> = FunctionDef{address: 0x004c406f, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051c2d6, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057cb67, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cb85, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x0059b107, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0059b550, function_type: PhantomData};
}

// ZTHabitat class functions
pub mod zthabitat {
    use super::*;

    pub const RECALCULATE_VIEWING_AREAS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040f55a, function_type: PhantomData};
    pub const SET_DIRTY_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040f5a9, function_type: PhantomData};
    pub const IS_SHOW_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0040fba2, function_type: PhantomData};
    pub const GET_SHOW_INFO_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0040fbc7, function_type: PhantomData};
    pub const GET_GATE_TILE_IN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00410349, function_type: PhantomData};
    pub const GET_ALL_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8) -> *const i32> = FunctionDef{address: 0x00410def, function_type: PhantomData};
    pub const GET_SPECIES_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00410f26, function_type: PhantomData};
    pub const GET_GATE_TILE_OUT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00411285, function_type: PhantomData};
    pub const GET_NUM_ANIMALS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x00412167, function_type: PhantomData};
    pub const GET_OBJECT_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00415a41, function_type: PhantomData};
    pub const GET_FOLIAGE_DENSITY_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00415ada, function_type: PhantomData};
    pub const GET_ROCK_DENSITY_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00415b73, function_type: PhantomData};
    pub const GET_ELEVATION_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00415c0c, function_type: PhantomData};
    pub const GET_SHELTER_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00415ca5, function_type: PhantomData};
    pub const GET_TOY_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00415d3e, function_type: PhantomData};
    pub const GET_HABITAT_RATING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8) -> f32> = FunctionDef{address: 0x00415dd7, function_type: PhantomData};
    pub const GET_TERRAIN_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x004160ec, function_type: PhantomData};
    pub const GET_MOST_SUITABLE_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004161f5, function_type: PhantomData};
    pub const NEEDS_SHOW_KEEPER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0041680c, function_type: PhantomData};
    pub const CLEAR_AMPHIBIOUS_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00417460, function_type: PhantomData};
    pub const SET_IS_NOT_SHOW_EXHIBIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041748d, function_type: PhantomData};
    pub const GET_HABITAT_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0041ecab, function_type: PhantomData};
    pub const GET_NUM_ANGRY_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x0042179a, function_type: PhantomData};
    pub const GET_AVG_ANIMAL_HAPPINESS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042336d, function_type: PhantomData};
    pub const BLOCK_SERVICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool, bool) -> u32> = FunctionDef{address: 0x00423e01, function_type: PhantomData};
    pub const GET_RANDOM_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> *const u32> = FunctionDef{address: 0x00428741, function_type: PhantomData};
    pub const ACCEPT_DONATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0042ec49, function_type: PhantomData};
    pub const GET_NUM_KEEPERS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042f5c9, function_type: PhantomData};
    pub const GET_RANDOM_TILE_IN_DIRECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const i32> = FunctionDef{address: 0x0042f6a9, function_type: PhantomData};
    pub const GET_NUM_UNDERWATER_TILES: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042fbf2, function_type: PhantomData};
    pub const ADD_UNDERWATER_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0042fce0, function_type: PhantomData};
    pub const GET_UNDERWATER_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0042fd50, function_type: PhantomData};
    pub const GET_RANDOM_UNDERWATER_TILE: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x0042fd73, function_type: PhantomData};
    pub const GET_ADULT_GENDER_SPECIES_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, *const i32) -> *const u32> = FunctionDef{address: 0x00430c41, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043572c, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00435762, function_type: PhantomData};
    pub const UPDATE_PORTALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043578f, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004357c6, function_type: PhantomData};
    pub const GET_NUM_ANIMALS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool) -> i32> = FunctionDef{address: 0x004388d7, function_type: PhantomData};
    pub const GET_COMPATIBLE_ANIMAL_RATING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x00438d7b, function_type: PhantomData};
    pub const GET_NUM_ADULT_ANIMALS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x00438e14, function_type: PhantomData};
    pub const GET_ATTRACTIVENESS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0043aaea, function_type: PhantomData};
    pub const GET_SPECIES_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32)> = FunctionDef{address: 0x0043c248, function_type: PhantomData};
    pub const GET_NUM_ADULT_ANIMALS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool) -> i32> = FunctionDef{address: 0x0043c376, function_type: PhantomData};
    pub const GET_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x0044097c, function_type: PhantomData};
    pub const GET_NUM_SICK_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x00440d0e, function_type: PhantomData};
    pub const GET_RANDOM_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0044149f, function_type: PhantomData};
    pub const RECALCULATE_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00444827, function_type: PhantomData};
    pub const CHECK_ESCAPABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00446088, function_type: PhantomData};
    pub const CONSTRUCT_SURROUNDING_SPECIES_LIST: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x00446265, function_type: PhantomData};
    pub const GET_SURROUNDING_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00446436, function_type: PhantomData};
    pub const SET_ANIMAL_CONDITIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const i32, *const u32)> = FunctionDef{address: 0x00447164, function_type: PhantomData};
    pub const REVISE_SPECIES_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00447dc1, function_type: PhantomData};
    pub const HAS_BLDG: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00448111, function_type: PhantomData};
    pub const IS_AMPHIBIOUS_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> bool> = FunctionDef{address: 0x00448c79, function_type: PhantomData};
    pub const GET_CLOSE_OUTSIDE_TILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x00448cb7, function_type: PhantomData};
    pub const ADD_SPECIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00448f6b, function_type: PhantomData};
    pub const SET_DETERIORATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00449a7b, function_type: PhantomData};
    pub const RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0044b900, function_type: PhantomData};
    pub const CREATE_EDGE_PAIRS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044b95c, function_type: PhantomData};
    pub const CREATE_VIEWING_AREAS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044ba57, function_type: PhantomData};
    pub const ADD_SEEDS_ON_STACK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0044bb92, function_type: PhantomData};
    pub const ADD_HABITAT_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x0044bc61, function_type: PhantomData};
    pub const ADD_CONTIGUOUS_SPAN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, u32, u32)> = FunctionDef{address: 0x0044bca0, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> *const u32> = FunctionDef{address: 0x0044dc0d, function_type: PhantomData};
    pub const SPECIES_SUITABILITY_CACHE_ALLOC: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> *const u32> = FunctionDef{address: 0x0044df16, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044df34, function_type: PhantomData};
    pub const GET_EDGE_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> *const i32> = FunctionDef{address: 0x0044e6b1, function_type: PhantomData};
    pub const PATH_PLACED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0044ea19, function_type: PhantomData};
    pub const ADD_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0044efa4, function_type: PhantomData};
    pub const ADD_SHOW_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x00458610, function_type: PhantomData};
    pub const REMOVE_SHOW_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8> = FunctionDef{address: 0x004586b9, function_type: PhantomData};
    pub const SEND_MAINT_WORKER_CLEANUP_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004589eb, function_type: PhantomData};
    pub const CLEAR_SHOW_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00458a88, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00458cab, function_type: PhantomData};
    pub const SPECIES_SUITABILITY_CACHE_DTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00458ecf, function_type: PhantomData};
    pub const SPECIES_SUITABILITY_CACHE_CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00458f8e, function_type: PhantomData};
    pub const REMOVE_VIEWING_AREAS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00458fe2, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x00459034, function_type: PhantomData};
    pub const MOVE_GATE_TO_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0046616c, function_type: PhantomData};
    pub const MOVE_GATE_TO_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00466236, function_type: PhantomData};
    pub const HAS_KEEPER_ASSIGNED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00468454, function_type: PhantomData};
    pub const GET_POPULARITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00468732, function_type: PhantomData};
    pub const GET_SICKLY_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004704c5, function_type: PhantomData};
    pub const GET_NEAREST_SICK_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i8) -> *const i32> = FunctionDef{address: 0x004705b9, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00479b73, function_type: PhantomData};
    pub const ADD_BABY_BORN_BONUS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0047f35b, function_type: PhantomData};
    pub const GET_UNDESIRABLE_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, i32)> = FunctionDef{address: 0x00483a67, function_type: PhantomData};
    pub const GET_NEAREST_CLEAR_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0048ac91, function_type: PhantomData};
    pub const GET_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00492ca3, function_type: PhantomData};
    pub const GET_TANK_DEPTH_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x0049380b, function_type: PhantomData};
    pub const GET_TANK_CLEANLINESS_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x004938a4, function_type: PhantomData};
    pub const GET_TANK_SALINITY_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x0049393d, function_type: PhantomData};
    pub const GET_RANDOM_CLEAR_TILE_AHEAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i32> = FunctionDef{address: 0x00497ad1, function_type: PhantomData};
    pub const GET_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00498958, function_type: PhantomData};
    pub const ADD_FOUND_SPECIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00498f05, function_type: PhantomData};
    pub const NEEDS_SERVICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> u32> = FunctionDef{address: 0x0049d202, function_type: PhantomData};
    pub const GET_NUM_HUNGRY_FOODLESS_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x0049d9e2, function_type: PhantomData};
    pub const GET_OUTERMOST_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0049e12a, function_type: PhantomData};
    pub const GET_NEEDY_NESTED_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i32> = FunctionDef{address: 0x0049e8fa, function_type: PhantomData};
    pub const SET_TIME_LAST_SERVICED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool)> = FunctionDef{address: 0x0049e950, function_type: PhantomData};
    pub const GET_ADJACENT_CLEAR_TILE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0049e9c2, function_type: PhantomData};
    pub const GET_GATE_TILE_PASS_OUT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0049ebce, function_type: PhantomData};
    pub const GET_RANDOM_HUNGRY_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool, *const u32) -> *const i32> = FunctionDef{address: 0x0049f01a, function_type: PhantomData};
    pub const GET_NUM_SICKLY_ANIMALS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> i32> = FunctionDef{address: 0x0049f165, function_type: PhantomData};
    pub const TRIGGER_KEEPER_ARRIVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x0049f347, function_type: PhantomData};
    pub const GET_NEAREST_KEEPER_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, bool) -> i32> = FunctionDef{address: 0x0049fe15, function_type: PhantomData};
    pub const GET_SMALLEST_KEEPER_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, bool) -> i32> = FunctionDef{address: 0x004a0025, function_type: PhantomData};
    pub const GET_NUM_KEEPER_FOOD_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x004a01c8, function_type: PhantomData};
    pub const GET_RANDOM_KEEPER_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, bool) -> i32> = FunctionDef{address: 0x004a01f9, function_type: PhantomData};
    pub const GET_NEAREST_CLEAR_WATER_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x004a0d77, function_type: PhantomData};
    pub const GET_NEAREST_DIRT_PILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> i32> = FunctionDef{address: 0x004a2ab8, function_type: PhantomData};
    pub const ADD_WATER_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004a3687, function_type: PhantomData};
    pub const GET_WATER_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004a36da, function_type: PhantomData};
    pub const GET_RANDOM_WATER_TILE: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> i32> = FunctionDef{address: 0x004a3807, function_type: PhantomData};
    pub const GET_NUM_WATER_TILES: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a390e, function_type: PhantomData};
    pub const ADD_LAND_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004a3979, function_type: PhantomData};
    pub const GET_LAND_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004a39cc, function_type: PhantomData};
    pub const GET_NUM_LAND_TILES: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a39ef, function_type: PhantomData};
    pub const GET_AMOUNT_KEEPER_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool) -> i32> = FunctionDef{address: 0x004a85da, function_type: PhantomData};
    pub const GET_NUM_DIRT_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x004a8940, function_type: PhantomData};
    pub const IS_BEING_SERVICED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004a89cb, function_type: PhantomData};
    pub const GET_GATE_TILE_PASS_IN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004a8a23, function_type: PhantomData};
    pub const GET_SPECIES_RATING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> f32> = FunctionDef{address: 0x004d92db, function_type: PhantomData};
    pub const GENERATE_FACES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool, *const u32) -> bool> = FunctionDef{address: 0x004d9953, function_type: PhantomData};
    pub const GET_RANDOM_ANIMAL: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x004e7364, function_type: PhantomData};
    pub const GET_RANDOM_CLEAR_TILE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool) -> *const u32> = FunctionDef{address: 0x004e73aa, function_type: PhantomData};
    pub const GET_RANDOM_CLEAR_TILE_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool, bool) -> u32> = FunctionDef{address: 0x004e73e8, function_type: PhantomData};
    pub const ADD_CLEAR_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32, bool)> = FunctionDef{address: 0x004e74dc, function_type: PhantomData};
    pub const GET_NEAR_CLEAR_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> i32> = FunctionDef{address: 0x004e7a7d, function_type: PhantomData};
    pub const GET_TILES_COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x004f3a31, function_type: PhantomData};
    pub const GET_SURROUNDING_SPECIES: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const i32> = FunctionDef{address: 0x004fb11c, function_type: PhantomData};
    pub const REMOVE_SPECIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004fbe4f, function_type: PhantomData};
    pub const SEND_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x004ffe80, function_type: PhantomData};
    pub const ADD_TO_BUILDING_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32)> = FunctionDef{address: 0x00507150, function_type: PhantomData};
    pub const ADDITIONAL_SCENERY_SUITABILITY_CHANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00507645, function_type: PhantomData};
    pub const ADD_AMPHIBIOUS_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8> = FunctionDef{address: 0x005078d3, function_type: PhantomData};
    pub const REMOVE_AMPHIBIOUS_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00507a90, function_type: PhantomData};
    pub const GET_FOOD_TO_LEAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool) -> i32> = FunctionDef{address: 0x00507ff8, function_type: PhantomData};
    pub const GET_RANDOM_LAND_TILE: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x0050881b, function_type: PhantomData};
    pub const REMOVE_FROM_ALL_VAS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0050bb53, function_type: PhantomData};
    pub const REMOVE_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0050bc94, function_type: PhantomData};
    pub const GET_VIEWING_AREAS_WITH_GUESTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0058ae2c, function_type: PhantomData};
    pub const GET_NEAREST_VIEWING_AREA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> i32> = FunctionDef{address: 0x0058b46e, function_type: PhantomData};
    pub const REMOVE_FOOD_TARGET_FOR_ALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0059a9d9, function_type: PhantomData};
    pub const REMOVE_FOOD_TARGET: FunctionDef<unsafe extern "stdcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x0059aa67, function_type: PhantomData};
    pub const GET_SHOW_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0059e0a9, function_type: PhantomData};
    pub const HAS_PORTAL_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0059e9a3, function_type: PhantomData};
    pub const IS_SHOW_STOPPED: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059f988, function_type: PhantomData};
    pub const IS_SHOW_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x005a3585, function_type: PhantomData};
    pub const PLAY_SHOW_START_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a3d80, function_type: PhantomData};
    pub const REMOVE_SHOW_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005aa4d9, function_type: PhantomData};
    pub const REMOVE_SHOW_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x005aa75e, function_type: PhantomData};
    pub const ADD_SHOW_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x005ab1e7, function_type: PhantomData};
    pub const ADD_SHOW_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x005ab354, function_type: PhantomData};
    pub const SET_IS_SHOW_EXHIBIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ab661, function_type: PhantomData};
    pub const RESET_UNIT_AI: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae440, function_type: PhantomData};
    pub const VALIDATE_POSITIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae51e, function_type: PhantomData};
    pub const SET_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005aedbd, function_type: PhantomData};
    pub const RECREATE_OAS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b2ffb, function_type: PhantomData};
    pub const REMOVE_HABITAT_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b3709, function_type: PhantomData};
    pub const TRIGGER_DEATH_ARRIVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00605b8e, function_type: PhantomData};
    pub const HILITE_SHOW_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x00605c02, function_type: PhantomData};
    pub const HILITE_AMPHIBIOUS_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x00605c80, function_type: PhantomData};
}

// ZTHabitatCell class functions
pub mod zthabitatcell {
    use super::*;

    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x00604af2, function_type: PhantomData};
}

// ZTHabitatMgr class functions
pub mod zthabitatmgr {
    use super::*;

    pub const GET_NON_WORLD_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00401893, function_type: PhantomData};
    pub const GET_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i32> = FunctionDef{address: 0x0040fb2f, function_type: PhantomData};
    pub const GET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> u32> = FunctionDef{address: 0x00410bf9, function_type: PhantomData};
    pub const GET_ZOO_ENTRANCE_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00410d04, function_type: PhantomData};
    pub const SCENERY_ENTITY_CHANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00417295, function_type: PhantomData};
    pub const REPLACE_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041ec94, function_type: PhantomData};
    pub const GET_NUM_SPECIES: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x0041f0a6, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004356f3, function_type: PhantomData};
    pub const UPDATE_GATES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00435a0d, function_type: PhantomData};
    pub const GET_NONEMPTY_NON_WORLD_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x00440d9a, function_type: PhantomData};
    pub const RECALCULATE_DETERIORATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00449920, function_type: PhantomData};
    pub const ADD_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0044c7b2, function_type: PhantomData};
    pub const DO_TANK_CHECK: FunctionDef<unsafe extern "stdcall" fn(i32) -> bool> = FunctionDef{address: 0x0044c8ab, function_type: PhantomData};
    pub const MORPH_EXHIBIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0044ca8c, function_type: PhantomData};
    pub const FENCE_PLACED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x0044ce67, function_type: PhantomData};
    pub const CAN_FIND_PATH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0044d598, function_type: PhantomData};
    pub const CLEAR_PATHFINDING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044dab9, function_type: PhantomData};
    pub const DO_SHOW_CHECK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i8) -> bool> = FunctionDef{address: 0x0044e1e8, function_type: PhantomData};
    pub const CREATE_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u32, u32, *const u32)> = FunctionDef{address: 0x0044e389, function_type: PhantomData};
    pub const NAME_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0044e43e, function_type: PhantomData};
    pub const PLACE_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0044e4eb, function_type: PhantomData};
    pub const GET_NEXT_NUM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0044e9f9, function_type: PhantomData};
    pub const PATH_PLACED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00451d6d, function_type: PhantomData};
    pub const RECALCULATE_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045348c, function_type: PhantomData};
    pub const BREAK_AMPHIBIOUS_CONNECTION: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00458f21, function_type: PhantomData};
    pub const DECREMENT_HABITAT_NUM: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045bbf6, function_type: PhantomData};
    pub const FIND_BETTER_GATES_FOR_NEIGHBORS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0045c7c2, function_type: PhantomData};
    pub const SNAP_TANK_WALLS_INWARD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> bool> = FunctionDef{address: 0x0045c80a, function_type: PhantomData};
    pub const CHECK_EXHIBIT_MORPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x0045ce9a, function_type: PhantomData};
    pub const UPDATE_AMPHIBIOUS_NEIGHBORS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x0045cf03, function_type: PhantomData};
    pub const UPDATE_SHOW_NEIGHBORS_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x0045cf65, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x004635aa, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00463737, function_type: PhantomData};
    pub const REPLACE_FENCE_WITH_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004666c5, function_type: PhantomData};
    pub const CHECK_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, *const i32, bool) -> i32> = FunctionDef{address: 0x0046676a, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00479a54, function_type: PhantomData};
    pub const ENTER_NEW_MONTH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048430c, function_type: PhantomData};
    pub const FENCE_REPLACED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x004868da, function_type: PhantomData};
    pub const CREATE_DOUBLE_FENCE: FunctionDef<unsafe extern "stdcall" fn(i32) -> *const i32> = FunctionDef{address: 0x00486bb0, function_type: PhantomData};
    pub const MERGE_TANKS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0048712c, function_type: PhantomData};
    pub const GET_MERGE_TANK_WALLS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const c_void)> = FunctionDef{address: 0x00487498, function_type: PhantomData};
    pub const SPLIT_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x004877bf, function_type: PhantomData};
    pub const GET_NEXT_FENCE_PAIR_TAIL_0X487E3B: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u32, u8, u8, u32, u32, u8) -> u32> = FunctionDef{address: 0x00487e3b, function_type: PhantomData};
    pub const GET_NEXT_FENCE_PAIR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, u32, bool) -> u32> = FunctionDef{address: 0x00487f34, function_type: PhantomData};
    pub const GET_OUTERMOST_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0049e173, function_type: PhantomData};
    pub const GET_NEEDY_NESTED_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const i32) -> *const u32> = FunctionDef{address: 0x0049e91f, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6b2c, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x004c7e6c, function_type: PhantomData};
    pub const CREATE_WORLD_HABITAT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c842e, function_type: PhantomData};
    pub const AFTER_ENTITY_CHANGE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32, *const u32, bool, u8)> = FunctionDef{address: 0x004d89b2, function_type: PhantomData};
    pub const BEFORE_ENTITY_CHANGE: FunctionDef<unsafe extern "stdcall" fn(*const i32)> = FunctionDef{address: 0x004d8a4d, function_type: PhantomData};
    pub const ENTITY_PLACED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004d8bd7, function_type: PhantomData};
    pub const ENTITY_ABOUT_TO_BE_PLACED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004d8cd2, function_type: PhantomData};
    pub const TERRAIN_ABOUT_TO_BE_CHANGED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32)> = FunctionDef{address: 0x004db967, function_type: PhantomData};
    pub const TERRAIN_CHANGED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32)> = FunctionDef{address: 0x004dbc79, function_type: PhantomData};
    pub const CHECK_ENTER_HABITAT: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004e8537, function_type: PhantomData};
    pub const FORMAT_HABITAT_MESSAGE: FunctionDef<unsafe extern "stdcall" fn(*const u32, u32, i32) -> *const u32> = FunctionDef{address: 0x004e877d, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050363d, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00503712, function_type: PhantomData};
    pub const ENTITY_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x0050a4de, function_type: PhantomData};
    pub const ENTITY_ABOUT_TO_BE_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0050a5db, function_type: PhantomData};
    pub const LEADS_TO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x0050adf9, function_type: PhantomData};
    pub const REPLACE_GATE_WITH_FENCE: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> bool> = FunctionDef{address: 0x0050b0c8, function_type: PhantomData};
    pub const PATH_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0050bae5, function_type: PhantomData};
    pub const FENCE_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32)> = FunctionDef{address: 0x0050c3d8, function_type: PhantomData};
    pub const REMOVE_HABITAT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0050c515, function_type: PhantomData};
    pub const CLEAR_STAFF_HABITAT: FunctionDef<unsafe extern "stdcall" fn(*const u32)> = FunctionDef{address: 0x0050c6b8, function_type: PhantomData};
    pub const GET_GRANDSTANDS: FunctionDef<unsafe extern "stdcall" fn(u16, *const i32)> = FunctionDef{address: 0x0050c783, function_type: PhantomData};
    pub const EMPTY_GRANDSTANDS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16)> = FunctionDef{address: 0x0050c813, function_type: PhantomData};
    pub const GET_NUM_NON_SHOW_NON_WORLD_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0052ffbc, function_type: PhantomData};
    pub const CREATE_WORLD_HABITAT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, i32, i32)> = FunctionDef{address: 0x0058e607, function_type: PhantomData};
    pub const NAME_LOADED_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005939fb, function_type: PhantomData};
    pub const MARK_ZOO_EXTERIOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00594729, function_type: PhantomData};
    pub const FILL_ZOO_EXTERIOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00594848, function_type: PhantomData};
    pub const HIGHLIGHT_HABITAT: FunctionDef<unsafe extern "stdcall" fn(*const u32, bool)> = FunctionDef{address: 0x0059a6b7, function_type: PhantomData};
    pub const UNHIGHLIGHT_HABITAT: FunctionDef<unsafe extern "stdcall" fn(*const u32)> = FunctionDef{address: 0x0059a735, function_type: PhantomData};
    pub const CAN_SEE_SHOW_FROM_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0059e306, function_type: PhantomData};
    pub const CAN_SEE_HABITAT_FROM_BUILDING: FunctionDef<unsafe extern "cdecl" fn(u32, i32) -> u32> = FunctionDef{address: 0x0059e349, function_type: PhantomData};
    pub const HABITAT_SEEN_FROM_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i32> = FunctionDef{address: 0x005a2b61, function_type: PhantomData};
    pub const CHECK_SHOW_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x005aaed2, function_type: PhantomData};
    pub const REMOVE_ALL_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b11d2, function_type: PhantomData};
    pub const CLEAR_ALL_STAFF_HABITATS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b121b, function_type: PhantomData};
    pub const UPDATE_SHOW_NEIGHBORS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005b2d3a, function_type: PhantomData};
    pub const UPDATE_AMPHIBIOUS_NEIGHBORS_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005b2e8a, function_type: PhantomData};
    pub const CHECK_AMPHIBIOUS_NEIGHBOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x005b2fa1, function_type: PhantomData};
    pub const HABITAT_TILE_CHANGED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005b3a77, function_type: PhantomData};
    pub const REMOVE_HABITAT_1: FunctionDef<unsafe extern "stdcall" fn(i32)> = FunctionDef{address: 0x005b66ea, function_type: PhantomData};
    pub const SPLIT_TANK_INTO_LAND: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x006044a5, function_type: PhantomData};
    pub const FIND_BEST_PLACE_FOR_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0060477c, function_type: PhantomData};
    pub const TERRAIN_TILE_CHANGED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0060497a, function_type: PhantomData};
    pub const GET_NUM_FAMILIES: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x006049b5, function_type: PhantomData};
    pub const GET_AVERAGE_HABITAT_ATTRACTIVENESS: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x00604aae, function_type: PhantomData};
}

// ZTHabitatSpeciesRatingCacheEntry class functions
pub mod zthabitatspeciesratingcacheentry {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004dbf9f, function_type: PhantomData};
}

// ZTHabitatSuitabilityRecord class functions
pub mod zthabitatsuitabilityrecord {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00446aeb, function_type: PhantomData};
}

// ZTHelicopter class functions
pub mod zthelicopter {
    use super::*;

    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046b1dd, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x00482cf1, function_type: PhantomData};
    pub const VALIDATE_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool, bool)> = FunctionDef{address: 0x00482d12, function_type: PhantomData};
    pub const SET_WORLD_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0048bf41, function_type: PhantomData};
    pub const GET_NEXT_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, *const u32, u32)> = FunctionDef{address: 0x0048c0c6, function_type: PhantomData};
    pub const DONE_TRANQ: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048c434, function_type: PhantomData};
    pub const GET_GOAL_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0048c9ef, function_type: PhantomData};
    pub const SET_BUILDING_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, IVec3)> = FunctionDef{address: 0x0048cf57, function_type: PhantomData};
    pub const START_LOOP_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048d645, function_type: PhantomData};
    pub const STOP_LOOP_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a0894, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a08bf, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004a08e6, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004e5629, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e5656, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004e56e9, function_type: PhantomData};
    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005066ff, function_type: PhantomData};
    pub const VALIDATE_POSITION_INNER: FunctionDef<unsafe extern "stdcall" fn(u32)> = FunctionDef{address: 0x0050675f, function_type: PhantomData};
    pub const VALIDATE_TANK_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005067be, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005067d5, function_type: PhantomData};
    pub const UPDATE_LOOP_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005067f0, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00506807, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00506894, function_type: PhantomData};
    pub const DO_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00506900, function_type: PhantomData};
    pub const SET_MODE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00506990, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0061a0af, function_type: PhantomData};
    pub const SET_DEST_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0061a117, function_type: PhantomData};
    pub const GET_MOVE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061a192, function_type: PhantomData};
}

// ZTHelicopterType class functions
pub mod zthelicoptertype {
    use super::*;

    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040d401, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL_AIR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0048c344, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004aa6a8, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa866, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c42ff, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004e5725, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL_GROUND: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x005068e4, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051c7b5, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057cb90, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cbae, function_type: PhantomData};
    pub const GET_FLY_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0061a2b4, function_type: PhantomData};
}

// ZTItem class functions
pub mod ztitem {
    use super::*;

    pub const GET_ITEM_BY_ID: FunctionDef<unsafe extern "cdecl" fn(i32) -> *const i32> = FunctionDef{address: 0x00449f50, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x00464b90, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void) -> bool> = FunctionDef{address: 0x00464f00, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> *const c_void> = FunctionDef{address: 0x004651cf, function_type: PhantomData};
    pub const GET_ITEM: FunctionDef<unsafe extern "cdecl" fn(*const u8) -> u32> = FunctionDef{address: 0x004a84f3, function_type: PhantomData};
    pub const UNLOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057d336, function_type: PhantomData};
}

// ZTKeeper class functions
pub mod ztkeeper {
    use super::*;

    pub const SET_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041678b, function_type: PhantomData};
    pub const SET_TARGET_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004167db, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x00423b28, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00423c03, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32)> = FunctionDef{address: 0x00423cee, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00423d04, function_type: PhantomData};
    pub const DO_CONDITIONALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00423d84, function_type: PhantomData};
    pub const CHECK_ASSIGNED_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00423d95, function_type: PhantomData};
    pub const CLEANS_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0042404e, function_type: PhantomData};
    pub const GET_EVENTS_0X43F40D: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u32)> = FunctionDef{address: 0x0043f40d, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00449f4b, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00455444, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00457b2e, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00457b70, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00458759, function_type: PhantomData};
    pub const GET_GOAL_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x00471399, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004796d9, function_type: PhantomData};
    pub const UPDATE_GOALS_HABITAT_COUNT: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x0049d524, function_type: PhantomData};
    pub const GET_RANDOM_ASSIGNED_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0049db62, function_type: PhantomData};
    pub const F_HABITAT_ROUTINE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> u32> = FunctionDef{address: 0x0049ee0f, function_type: PhantomData};
    pub const IN_TARGET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x0049f6b7, function_type: PhantomData};
    pub const F_ROUTINE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool) -> bool> = FunctionDef{address: 0x004a86ba, function_type: PhantomData};
    pub const NOTIFY_HABITAT_NOT_COMING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004a879f, function_type: PhantomData};
    pub const DROP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e76bb, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004f9d83, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9da1, function_type: PhantomData};
    pub const F_ESCAPED_ANIMAL_ROUTINE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> u32> = FunctionDef{address: 0x0050de9f, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x00595386, function_type: PhantomData};
    pub const RESET_AI: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae772, function_type: PhantomData};
}

// ZTKeeperType class functions
pub mod ztkeepertype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004020f4, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040fea8, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00457b4e, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa6b4, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c32bd, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> bool> = FunctionDef{address: 0x004c34ae, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051bde7, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057ca95, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057cae0, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x0059b084, function_type: PhantomData};
}

// ZTMVTempEntity class functions
pub mod ztmvtempentity {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const c_void> = FunctionDef{address: 0x004df59d, function_type: PhantomData};
}

// ZTMVTempEntityList class functions
pub mod ztmvtempentitylist {
    use super::*;

    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00443e12, function_type: PhantomData};
    pub const ADD_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const i32) -> *const u32> = FunctionDef{address: 0x004df44e, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0060a912, function_type: PhantomData};
}

// ZTMaint class functions
pub mod ztmaint {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32)> = FunctionDef{address: 0x00439c06, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x00439c33, function_type: PhantomData};
    pub const DO_CONDITIONALS: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x00439c6e, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32) -> i32> = FunctionDef{address: 0x00439c73, function_type: PhantomData};
    pub const GET_GOAL_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const c_void) -> *const u32> = FunctionDef{address: 0x004725ea, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32) -> bool> = FunctionDef{address: 0x004794be, function_type: PhantomData};
    pub const FIND_FENCE_TO_FIX_ON_TILE: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x004a1f99, function_type: PhantomData};
    pub const IS_MATCHING_ENTITY_IN_WORLD: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const c_void, bool) -> bool> = FunctionDef{address: 0x004a2408, function_type: PhantomData};
    pub const IS_TARGETED: FunctionDef<unsafe extern "thiscall" fn(*const i32, i32) -> u32> = FunctionDef{address: 0x004a2768, function_type: PhantomData};
    pub const GET_RANDOM_ASSIGNED_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> u32> = FunctionDef{address: 0x004a95c9, function_type: PhantomData};
    pub const IS_TASK_AVAILABLE: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32) -> u32> = FunctionDef{address: 0x004a9742, function_type: PhantomData};
    pub const SET_NEW_TASK: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32)> = FunctionDef{address: 0x004a97c0, function_type: PhantomData};
    pub const FINISH_TASK: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004a97e5, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const i32> = FunctionDef{address: 0x004c5ecf, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x004c6056, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, u32) -> bool> = FunctionDef{address: 0x004c60bc, function_type: PhantomData};
    pub const DESTRUCTOR_BODY_0X50200F: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const i32> = FunctionDef{address: 0x0050200f, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, u8) -> *const u32> = FunctionDef{address: 0x0050205a, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const i32, bool)> = FunctionDef{address: 0x00502078, function_type: PhantomData};
    pub const TRASH_IN_TILE: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> i32> = FunctionDef{address: 0x0052d2b8, function_type: PhantomData};
    pub const UPDATE_FENCE_LIST: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x005942af, function_type: PhantomData};
    pub const GET_FENCE_LIST: FunctionDef<unsafe extern "cdecl" fn(*const c_void) -> *const c_void> = FunctionDef{address: 0x0060c122, function_type: PhantomData};
    pub const FIND_CLOSEST_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const c_void, *const c_void, bool, *const c_void) -> *const u32> = FunctionDef{address: 0x0060c2ca, function_type: PhantomData};
}

// ZTMaintTaskPool class functions
pub mod ztmainttaskpool {
    use super::*;

    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x00434e30, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32)> = FunctionDef{address: 0x00434e8b, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x005b11a2, function_type: PhantomData};
}

// ZTMaintType class functions
pub mod ztmainttype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const u32> = FunctionDef{address: 0x004020fa, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i8) -> u32> = FunctionDef{address: 0x0040ff21, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i8) -> u32> = FunctionDef{address: 0x004aa570, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004c3bb3, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32, u32) -> bool> = FunctionDef{address: 0x004c3d44, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const u32> = FunctionDef{address: 0x004c5ead, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const i32, *const u8) -> *const i32> = FunctionDef{address: 0x0051bf9e, function_type: PhantomData};
    pub const INIT_TASK_AVAILABILITY: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0051bfea, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const i32> = FunctionDef{address: 0x0057cafe, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const i32, u8) -> *const u32> = FunctionDef{address: 0x0057cb49, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const i32, i32, i32, u32)> = FunctionDef{address: 0x0059b0cf, function_type: PhantomData};
}

// ZTMapView class functions
pub mod ztmapview {
    use super::*;

    pub const CLEAR_CONFLICTING_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0040248a, function_type: PhantomData};
    pub const SET_HIGHLIGHTED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0040fcdb, function_type: PhantomData};
    pub const IS_UNDOING: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> u8> = FunctionDef{address: 0x0041749d, function_type: PhantomData};
    pub const SCROLL_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i8)> = FunctionDef{address: 0x00418da5, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x00419729, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00419eb2, function_type: PhantomData};
    pub const PREPARE_TO_DELETE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0041e145, function_type: PhantomData};
    pub const USE_CURSOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0043231a, function_type: PhantomData};
    pub const RENDER_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00432bd7, function_type: PhantomData};
    pub const SHOW_CURRENT_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x00433918, function_type: PhantomData};
    pub const CHECK_MOUSE_OVER_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00433b34, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004428a8, function_type: PhantomData};
    pub const HIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004429ce, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00442a1d, function_type: PhantomData};
    pub const GET_TEMP_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00443c33, function_type: PhantomData};
    pub const SET_CURRENT_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x00443d97, function_type: PhantomData};
    pub const HIGHLIGHT_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x00443daf, function_type: PhantomData};
    pub const CANCEL_ENTITY_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00443df7, function_type: PhantomData};
    pub const SET_MAP_SELECTION_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u8> = FunctionDef{address: 0x00449739, function_type: PhantomData};
    pub const HAS_UNDO_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> u32> = FunctionDef{address: 0x00458b5f, function_type: PhantomData};
    pub const GET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x00468a7d, function_type: PhantomData};
    pub const PICK_UP_SELECTED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046ab75, function_type: PhantomData};
    pub const HANDLE_CHAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0046bd7d, function_type: PhantomData};
    pub const SAVE_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047abeb, function_type: PhantomData};
    pub const REPLACE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, f32, bool) -> *const i32> = FunctionDef{address: 0x00486965, function_type: PhantomData};
    pub const FOLLOW_SELECTED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048c5e9, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP_TAIL_0X48CC9D: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0048cc9d, function_type: PhantomData};
    pub const REMOVE_SELECTED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x0048d065, function_type: PhantomData};
    pub const SET_SELECTED_ENTITY_TAIL_0X48D0C3: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0048d0c3, function_type: PhantomData};
    pub const DO_SNAKE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0048e56c, function_type: PhantomData};
    pub const DO_YSNAKE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, i32, i32)> = FunctionDef{address: 0x0048eb89, function_type: PhantomData};
    pub const DO_XSNAKE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3, i32, i32)> = FunctionDef{address: 0x0048ec4b, function_type: PhantomData};
    pub const SET_TANK_WALL_SNAKE_ORDER: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x0048edc3, function_type: PhantomData};
    pub const DO_SNAKE_TAIL_0X48F0FC: FunctionDef<unsafe extern "fastcall" fn(u32, i32, u32, u32, u32, i32, i32, u32, u32, i32, u32, u32, u32, u32, u32, u32, u8, u32, u8, u8, u8)> = FunctionDef{address: 0x0048f0fc, function_type: PhantomData};
    pub const SET_MAP_VIEW: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x004b0384, function_type: PhantomData};
    pub const SET_MAP_SELECTION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b05ab, function_type: PhantomData};
    pub const ROTATE_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004b06be, function_type: PhantomData};
    pub const ZOOM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004b072d, function_type: PhantomData};
    pub const SET_SELECTED_ENTITY_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004b2322, function_type: PhantomData};
    pub const CHECK_ZOOM_OPTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004b2868, function_type: PhantomData};
    pub const DESTROY_CURSORS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b2c84, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6c4c, function_type: PhantomData};
    pub const CLEAR_TAIL_0X4C6D20: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c6d20, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3f9e, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d402c, function_type: PhantomData};
    pub const INIT_CURSORS: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x004d40c4, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004d83d7, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004d8533, function_type: PhantomData};
    pub const PLACE_ENTITY_ON_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, f32, i32) -> *const i32> = FunctionDef{address: 0x004d9088, function_type: PhantomData};
    pub const SET_MAP_GRID: FunctionDef<unsafe extern "stdcall" fn(i8)> = FunctionDef{address: 0x004da07d, function_type: PhantomData};
    pub const COMMIT_TERRAFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004da19c, function_type: PhantomData};
    pub const GET_MAP_SELECTION_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004da53a, function_type: PhantomData};
    pub const UNDO_LAST_ACTION_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004de527, function_type: PhantomData};
    pub const SET_ENTITY_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const c_void, u32, u32, u32)> = FunctionDef{address: 0x004ded90, function_type: PhantomData};
    pub const CHECK_LAND_PLACEMENT: FunctionDef<unsafe extern "stdcall" fn(*const c_void, *const c_void) -> bool> = FunctionDef{address: 0x004df3e8, function_type: PhantomData};
    pub const CHECK_TANK_PLACEMENT: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32, *mut u32) -> bool> = FunctionDef{address: 0x004df688, function_type: PhantomData};
    pub const RENDER_1: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004df7e8, function_type: PhantomData};
    pub const IS_OBJECT_SURFACE_PLACEMENT: FunctionDef<unsafe extern "stdcall" fn(*const u32) -> bool> = FunctionDef{address: 0x004dfae5, function_type: PhantomData};
    pub const CHECK_FENCE_PLACEMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const u32, i32, i32, i32) -> bool> = FunctionDef{address: 0x004e027a, function_type: PhantomData};
    pub const SET_PLACE_GATE_MODE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004e1064, function_type: PhantomData};
    pub const SET_ENTITY_POSITION_TAIL_0X4E1564: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e1564, function_type: PhantomData};
    pub const GET_BASE_TILE_UNDER_WATER_SURFACE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32, i32) -> i32> = FunctionDef{address: 0x004e18a2, function_type: PhantomData};
    pub const SET_ENTITY_POSITION_TAIL_0X4E68BF: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x004e68bf, function_type: PhantomData};
    pub const FILL_CANVASES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004ec8bf, function_type: PhantomData};
    pub const VF_RETURN0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x004f0b1e, function_type: PhantomData};
    pub const HANDLE_KEY_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> u32> = FunctionDef{address: 0x004f0ee4, function_type: PhantomData};
    pub const CLEAR_UNDO_ACTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x004f16f0, function_type: PhantomData};
    pub const SET_TEMP_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3, bool, bool, bool)> = FunctionDef{address: 0x004f189a, function_type: PhantomData};
    pub const SET_ENTITY_POSITION_TAIL_0X4F885E: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u32, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x004f885e, function_type: PhantomData};
    pub const HANDLE_RIGHT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004f95e4, function_type: PhantomData};
    pub const CANCEL_CURRENT_OPERATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004f9621, function_type: PhantomData};
    pub const HANDLE_RIGHT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004f96fd, function_type: PhantomData};
    pub const CHECK_UNDO_BUFFER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004fa68c, function_type: PhantomData};
    pub const RENDER_CURRENT_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fb175, function_type: PhantomData};
    pub const CANCEL_DRAG: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ffa6b, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00502431, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005026cf, function_type: PhantomData};
    pub const REMOVE_HIGHLIGHTED_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x00509176, function_type: PhantomData};
    pub const SET_BULLDOZER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x005096e8, function_type: PhantomData};
    pub const REMOVE_ENTITY_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, f32, i8, *const i32, i8)> = FunctionDef{address: 0x0050a0b0, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i8)> = FunctionDef{address: 0x0050a432, function_type: PhantomData};
    pub const CHECK_FENCE_DELETES_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const i32) -> bool> = FunctionDef{address: 0x0050a6d5, function_type: PhantomData};
    pub const CONFIRM_MERGE_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x0050a8d8, function_type: PhantomData};
    pub const ADD_HABITAT_NAME_UNDO_ACTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0050ae37, function_type: PhantomData};
    pub const CONFIRM_REMOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0050bf8d, function_type: PhantomData};
    pub const SET_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00519ba0, function_type: PhantomData};
    pub const SET_MOUSE_SCROLL_DXDY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0051a33c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0051f80c, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x005205bc, function_type: PhantomData};
    pub const TAKE_SNAPSHOT: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x00532c75, function_type: PhantomData};
    pub const LOAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00592907, function_type: PhantomData};
    pub const SET_VIEW_CENTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x0059b90c, function_type: PhantomData};
    pub const ADD_UNDO_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32, *const u32, u32, u32, u32, u32, u32, *const i32, *const u32, i32, i32)> = FunctionDef{address: 0x005b32de, function_type: PhantomData};
    pub const SET_SELECTED_ENTITY_1: FunctionDef<unsafe extern "stdcall" fn(u32, u32)> = FunctionDef{address: 0x005b669e, function_type: PhantomData};
    pub const UNDO_LAST_ACTION_1: FunctionDef<unsafe extern "cdecl" fn(*const u32, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005b6710, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP_TAIL_0X5E7DB0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005e7db0, function_type: PhantomData};
    pub const CANCEL_TERRAFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x006097ef, function_type: PhantomData};
    pub const BREAK_RANDOM_FENCE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00609802, function_type: PhantomData};
    pub const DRAW_BACK_CUBE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32)> = FunctionDef{address: 0x00609ae0, function_type: PhantomData};
    pub const DRAW_FRONT_CUBE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32)> = FunctionDef{address: 0x00609ee1, function_type: PhantomData};
    pub const DRAW_LEFT_CUBE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32)> = FunctionDef{address: 0x0060a2e2, function_type: PhantomData};
    pub const DRAW_RIGHT_CUBE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32)> = FunctionDef{address: 0x0060a5da, function_type: PhantomData};
}

// ZTMarketing class functions
pub mod ztmarketing {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041f2ae, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00501288, function_type: PhantomData};
    pub const GET_FUNDING_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0052f586, function_type: PhantomData};
    pub const INCREASE_FUNDING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00589a66, function_type: PhantomData};
    pub const LOAD_CONFIGURATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x005916ff, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00591978, function_type: PhantomData};
    pub const SET_FUNDING_LEVEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00594f4f, function_type: PhantomData};
    pub const CLEAR_CONFIGURATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0d0c, function_type: PhantomData};
    pub const DECREASE_FUNDING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061a668, function_type: PhantomData};
}

// ZTMarketingMgr class functions
pub mod ztmarketingmgr {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x00435aac, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a0d7, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504f73, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504f89, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x00525657, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052580f, function_type: PhantomData};
    pub const LOAD_CONFIGURATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x005915e3, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00594129, function_type: PhantomData};
    pub const CLEAR_CONFIGURATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0ceb, function_type: PhantomData};
}

// ZTMegatile class functions
pub mod ztmegatile {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> u32> = FunctionDef{address: 0x0047cda7, function_type: PhantomData};
    pub const COPY_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x004c8a5a, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x00608d26, function_type: PhantomData};
}

// ZTMegatileMgr class functions
pub mod ztmegatilemgr {
    use super::*;

    pub const RECALCULATE_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041ffdc, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0043525b, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x00463c91, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00463e49, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504458, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005044fd, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x0058e82d, function_type: PhantomData};
}

// ZTMessageQueue class functions
pub mod ztmessagequeue {
    use super::*;

    pub const MESSAGE_CLICKED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0047fa78, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0047fbee, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0050314c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00520a08, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00606cef, function_type: PhantomData};
}

// ZTMiniMap class functions
pub mod ztminimap {
    use super::*;

    pub const ROTATE_XY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32, i32, i32)> = FunctionDef{address: 0x0044458a, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004445ca, function_type: PhantomData};
    pub const GET_TILE_COLOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0048ff22, function_type: PhantomData};
    pub const RENDER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00490c95, function_type: PhantomData};
    pub const SET_CENTER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x004aff88, function_type: PhantomData};
    pub const FILL_CANVASES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004b2477, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004d3f25, function_type: PhantomData};
    pub const ADJUST_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004d4f0b, function_type: PhantomData};
    pub const CLEAR_FOR_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d58ee, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00503494, function_type: PhantomData};
    pub const LOAD_TAIL_0X5210F8: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u16, u8, u32, u8, u8, u8, u32, u32, u32, u32, u32, u32, u32, u32, u32, u8, u8, u8) -> u32> = FunctionDef{address: 0x005210f8, function_type: PhantomData};
    pub const SET_DIMENSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x0058e416, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x0059bb5c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x00619477, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006198d7, function_type: PhantomData};
}

// ZTObservableArea class functions
pub mod ztobservablearea {
    use super::*;

    pub const GET_SPECIES_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x0042e909, function_type: PhantomData};
    pub const RECALCULATE_CHARACTERISTICS: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x00447a00, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0044ef63, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00459113, function_type: PhantomData};
    pub const ADD_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004f3b00, function_type: PhantomData};
}

// ZTPath class functions
pub mod ztpath {
    use super::*;

    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00443f75, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00443f93, function_type: PhantomData};
    pub const SET_SHAPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0044a20a, function_type: PhantomData};
    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0044a261, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00451b68, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00451bac, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00451c0b, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00477326, function_type: PhantomData};
    pub const GET_BLOCKING_RECT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004fbbee, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00500184, function_type: PhantomData};
    pub const VERIFY_SHAPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x00619f4a, function_type: PhantomData};
}

// ZTPathType class functions
pub mod ztpathtype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401f92, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040f9a9, function_type: PhantomData};
    pub const SHAPE_TO_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> i32> = FunctionDef{address: 0x0044a1a5, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00451b8a, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x00465a0a, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x00465c62, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa43a, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c24cf, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c2625, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504c2f, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504ce0, function_type: PhantomData};
}

// ZTResearchBranch class functions
pub mod ztresearchbranch {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041f1ba, function_type: PhantomData};
    pub const INCREASE_FUNDING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046c2e0, function_type: PhantomData};
    pub const GET_FUNDING_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00470d0f, function_type: PhantomData};
    pub const DAYS_REMAINING_ON_PROGRAM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x004eb1bf, function_type: PhantomData};
    pub const PCT_REMAINING_ON_PROGRAM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004eb1f2, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005018a2, function_type: PhantomData};
    pub const SET_CURRENT_PROGRAM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x0058fdef, function_type: PhantomData};
    pub const LOAD_BRANCH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00590832, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0059120b, function_type: PhantomData};
    pub const PICK_RANDOM_PROGRAM: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b09f6, function_type: PhantomData};
    pub const CLEAR_BRANCH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0da6, function_type: PhantomData};
    pub const DECREASE_FUNDING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061a547, function_type: PhantomData};
    pub const IS_COMPLETED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061a565, function_type: PhantomData};
}

// ZTResearchCategory class functions
pub mod ztresearchcategory {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050198d, function_type: PhantomData};
    pub const LOAD_CATEGORY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> bool> = FunctionDef{address: 0x00590b76, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00590d52, function_type: PhantomData};
    pub const CLEAR_CATEGORY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0d44, function_type: PhantomData};
    pub const IS_COMPLETED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061a598, function_type: PhantomData};
}

// ZTResearchMgr class functions
pub mod ztresearchmgr {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x00435a6f, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a923, function_type: PhantomData};
    pub const FORCE_RESEARCH: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0047e657, function_type: PhantomData};
    pub const LOAD_BRANCHES_TAIL_0X4CA6C0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004ca6c0, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504d37, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00504d55, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x0051e103, function_type: PhantomData};
    pub const LOAD_BRANCHES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0059064e, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00593c3c, function_type: PhantomData};
    pub const GET_PROGRAM: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i16> = FunctionDef{address: 0x005944b6, function_type: PhantomData};
    pub const GET_CATEGORY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i16> = FunctionDef{address: 0x00594595, function_type: PhantomData};
    pub const GET_BRANCH: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const i16> = FunctionDef{address: 0x0059466e, function_type: PhantomData};
    pub const SET_EFFECT_DISCOUNT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> bool> = FunctionDef{address: 0x0059b71d, function_type: PhantomData};
    pub const CLEAR_BRANCHES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0cb4, function_type: PhantomData};
    pub const LOAD_BRANCHES_TAIL_0X5CF13A: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32, u8, u32, u32, u32, u32, u32, u8, u32, u32, u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x005cf13a, function_type: PhantomData};
    pub const IS_COMPLETED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x0060ab1c, function_type: PhantomData};
}

// ZTResearchProgram class functions
pub mod ztresearchprogram {
    use super::*;

    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00501a3e, function_type: PhantomData};
    pub const ON_COMPLETION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0058fb83, function_type: PhantomData};
    pub const RESET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005900d8, function_type: PhantomData};
    pub const LOAD_PROGRAM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00590e00, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0059109b, function_type: PhantomData};
}

// ZTRubble class functions
pub mod ztrubble {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0045cc3b, function_type: PhantomData};
    pub const PLAY_EXPLOSION_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0047c73d, function_type: PhantomData};
    pub const PLAY_EXPLOSION_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0047c863, function_type: PhantomData};
    pub const SET_DRAW_DITHERED: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, *const u32)> = FunctionDef{address: 0x0048e32c, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0048e343, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0048e392, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0048e50d, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0048e52e, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0048e54e, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x006159c0, function_type: PhantomData};
    pub const GET_SELL_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x00615a89, function_type: PhantomData};
    pub const SET_DRAW_DITHERED_NO_RECURSE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u32)> = FunctionDef{address: 0x00615b1a, function_type: PhantomData};
}

// ZTRubbleType class functions
pub mod ztrubbletype {
    use super::*;

    pub const IS_WALKABLE_BY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0047c1dd, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0048e370, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004aa6ae, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa8a4, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c42a2, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0051ce38, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051d2cb, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057cbb9, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cbd7, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x005b0ebb, function_type: PhantomData};
}

// ZTScenarioChainGoal class functions
pub mod ztscenariochaingoal {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041ddf1, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00501860, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> *const u32> = FunctionDef{address: 0x00593793, function_type: PhantomData};
}

// ZTScenarioComplexGoal class functions
pub mod ztscenariocomplexgoal {
    use super::*;

    pub const LOAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041ddda, function_type: PhantomData};
    pub const GET_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041de3b, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0041de4d, function_type: PhantomData};
    pub const DISPLAY_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004f0016, function_type: PhantomData};
    pub const ZTSCENARIO_COMPLEX_GOAL_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005017ce, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00501884, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> *const u32> = FunctionDef{address: 0x0059364c, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i32)> = FunctionDef{address: 0x005950fd, function_type: PhantomData};
    pub const GET_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061ba16, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061ba57, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0061ba62, function_type: PhantomData};
    pub const SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0061baa7, function_type: PhantomData};
}

// ZTScenarioGoal class functions
pub mod ztscenariogoal {
    use super::*;

    pub const CREATE: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x0058e066, function_type: PhantomData};
    pub const SET_ICONS: FunctionDef<unsafe extern "cdecl" fn(*const c_void)> = FunctionDef{address: 0x0058e0c0, function_type: PhantomData};
    pub const MULTI_TRIGGER: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const i8, *const i8)> = FunctionDef{address: 0x00591375, function_type: PhantomData};
    pub const RESTORE_UI: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00592ea4, function_type: PhantomData};
}

// ZTScenarioMgr class functions
pub mod ztscenariomgr {
    use super::*;

    pub const END_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0048a408, function_type: PhantomData};
    pub const BEGIN_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004c998b, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00504b62, function_type: PhantomData};
    pub const PREPARE_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0058de8a, function_type: PhantomData};
    pub const COMMON_SETUP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8)> = FunctionDef{address: 0x0058ed1f, function_type: PhantomData};
    pub const RESUME_SCENARIO: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0058fb34, function_type: PhantomData};
    pub const SET_CASH: FunctionDef<unsafe extern "stdcall" fn(f32)> = FunctionDef{address: 0x005b0f17, function_type: PhantomData};
    pub const ADD_CASH: FunctionDef<unsafe extern "stdcall" fn(f32)> = FunctionDef{address: 0x0060ccc2, function_type: PhantomData};
}

// ZTScenarioSimpleGoal class functions
pub mod ztscenariosimplegoal {
    use super::*;

    pub const EVAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0041d665, function_type: PhantomData};
    pub const GET_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0041d754, function_type: PhantomData};
    pub const EVAL06: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0041da81, function_type: PhantomData};
    pub const EVAL03: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0041dcfa, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004240f5, function_type: PhantomData};
    pub const SET_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0042418c, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a7d6, function_type: PhantomData};
    pub const TRIGGER10: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0047e76a, function_type: PhantomData};
    pub const GET_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004f041e, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004f048c, function_type: PhantomData};
    pub const EVAL04: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x004f0ff2, function_type: PhantomData};
    pub const TRIGGER: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004fc783, function_type: PhantomData};
    pub const DO_DIALOG: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool)> = FunctionDef{address: 0x004fc812, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, bool) -> *const u32> = FunctionDef{address: 0x0058db3f, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i32)> = FunctionDef{address: 0x00595022, function_type: PhantomData};
    pub const LOAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00595083, function_type: PhantomData};
    pub const TRIGGER02: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a0a10, function_type: PhantomData};
    pub const TRIGGER04: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a0fc2, function_type: PhantomData};
    pub const TRIGGER07: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a1139, function_type: PhantomData};
    pub const TRIGGER03: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a13c5, function_type: PhantomData};
    pub const TRIGGER06: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a154a, function_type: PhantomData};
    pub const TRIGGER05: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005a17a8, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005b12c1, function_type: PhantomData};
    pub const EVAL08: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061badd, function_type: PhantomData};
    pub const EVAL11: FunctionDef<unsafe extern "fastcall" fn(i32) -> u32> = FunctionDef{address: 0x0061bb06, function_type: PhantomData};
    pub const EVAL12: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0061bc41, function_type: PhantomData};
    pub const EVAL13: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x0061bf58, function_type: PhantomData};
    pub const EVAL14: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0061bff3, function_type: PhantomData};
    pub const TRIGGER01: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0061c139, function_type: PhantomData};
    pub const TRIGGER08: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0061c27d, function_type: PhantomData};
    pub const TRIGGER09: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0061c408, function_type: PhantomData};
}

// ZTScenarioTimer class functions
pub mod ztscenariotimer {
    use super::*;

    pub const GET_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0040f121, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0042425d, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a04c, function_type: PhantomData};
    pub const DISPLAY_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004f042c, function_type: PhantomData};
    pub const GET_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004f0484, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004f0488, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0058e218, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, i32)> = FunctionDef{address: 0x005950ab, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005b130f, function_type: PhantomData};
    pub const LOAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0061c430, function_type: PhantomData};
}

// ZTScenery class functions
pub mod ztscenery {
    use super::*;

    pub const CHECK_DEAD_STATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x0041038b, function_type: PhantomData};
    pub const GET_TANK: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const i32> = FunctionDef{address: 0x00410460, function_type: PhantomData};
    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8)> = FunctionDef{address: 0x004104cd, function_type: PhantomData};
    pub const FORCE_IDLE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00410540, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0041294b, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00412972, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u8)> = FunctionDef{address: 0x00412999, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0041e075, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0041e080, function_type: PhantomData};
    pub const GET_SELL_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> f32> = FunctionDef{address: 0x0041ec7f, function_type: PhantomData};
    pub const GET_ESTHETIC_BONUS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32) -> i32> = FunctionDef{address: 0x0041f05c, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00427340, function_type: PhantomData};
    pub const GET_GAWK_TILE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x004297dc, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x0043306b, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32)> = FunctionDef{address: 0x00434a75, function_type: PhantomData};
    pub const SET_NAME: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8)> = FunctionDef{address: 0x00449515, function_type: PhantomData};
    pub const IS_ON_ALAND_TILE: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x0044a5eb, function_type: PhantomData};
    pub const FORCE_DEAD_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0044a6ae, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, u32) -> bool> = FunctionDef{address: 0x0044f625, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8) -> bool> = FunctionDef{address: 0x00477b03, function_type: PhantomData};
    pub const TURN_TO_RUBBLE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0047c2ac, function_type: PhantomData};
    pub const MORPH: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, i8)> = FunctionDef{address: 0x0048663a, function_type: PhantomData};
    pub const GET_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u32> = FunctionDef{address: 0x004937a4, function_type: PhantomData};
    pub const IS_ON_AWATER_TILE: FunctionDef<unsafe extern "fastcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x004f2ad3, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004f40af, function_type: PhantomData};
    pub const SET_FOOD_UNITS: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32)> = FunctionDef{address: 0x004f429d, function_type: PhantomData};
    pub const GET_ONLY_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004f84b0, function_type: PhantomData};
    pub const GET_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004f84c2, function_type: PhantomData};
    pub const IS_SELECTABLE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004fb59e, function_type: PhantomData};
    pub const SET_AMOUNT_FOOD_UNITS_DELTA: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004fdc63, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i8)> = FunctionDef{address: 0x004fe778, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> bool> = FunctionDef{address: 0x00593f72, function_type: PhantomData};
    pub const GET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u32> = FunctionDef{address: 0x006067d1, function_type: PhantomData};
}

// ZTSceneryType class functions
pub mod ztscenerytype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00401fb1, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040f821, function_type: PhantomData};
    pub const GET_PURCHASE_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0040fbb6, function_type: PhantomData};
    pub const VF_RETURN0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004104ca, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00412977, function_type: PhantomData};
    pub const IS_WALKABLE_BY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00414810, function_type: PhantomData};
    pub const IS_ZOO_GATE: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a4389, function_type: PhantomData};
    pub const GET_RANDOM_THOUGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a8481, function_type: PhantomData};
    pub const GET_NUM_THOUGHTS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a84d0, function_type: PhantomData};
    pub const GET_SOUND_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void) -> u32> = FunctionDef{address: 0x004a9409, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa3ff, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004ba5b0, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> bool> = FunctionDef{address: 0x004bb022, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x004bf2d4, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x004cbc59, function_type: PhantomData};
    pub const GET_HELP_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004e9e89, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x004f45e2, function_type: PhantomData};
    pub const GET_ONLY_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u8> = FunctionDef{address: 0x004f84bb, function_type: PhantomData};
    pub const GET_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u8> = FunctionDef{address: 0x004f84cd, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00501080, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0051b091, function_type: PhantomData};
}

// ZTShow class functions
pub mod ztshow {
    use super::*;

    pub const IS_IN_PROGRESS: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x004521ae, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046df38, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00485448, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004cca2c, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f28c3, function_type: PhantomData};
    pub const STARTED: FunctionDef<unsafe extern "thiscall" fn(*const u32, i16) -> u16> = FunctionDef{address: 0x0059e08e, function_type: PhantomData};
    pub const CHECK_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x0059e2bd, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059e773, function_type: PhantomData};
    pub const GET_SHOW_SCRIPT_STATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0059eb99, function_type: PhantomData};
    pub const ABOUT_TO_START: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool) -> u32> = FunctionDef{address: 0x0059ec16, function_type: PhantomData};
    pub const CLEAR_SHOW_SCRIPT_STATES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059f79e, function_type: PhantomData};
    pub const RUN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a21c5, function_type: PhantomData};
    pub const PREPARE_CURRENT_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const bool) -> i32> = FunctionDef{address: 0x005a247c, function_type: PhantomData};
    pub const RUN_CURRENT_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x005a24be, function_type: PhantomData};
    pub const DO_CURRENT_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x005a2508, function_type: PhantomData};
    pub const START: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a3db4, function_type: PhantomData};
    pub const RESOLVE_NEXT_SCHEDULED_SCRIPT_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a3dcc, function_type: PhantomData};
    pub const STOP_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005a4057, function_type: PhantomData};
    pub const VALIDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x005a4266, function_type: PhantomData};
    pub const GATHER_UNITS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x005a4519, function_type: PhantomData};
    pub const DO_KEEPER_EVENT_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, *const u32)> = FunctionDef{address: 0x005a6730, function_type: PhantomData};
    pub const DO_TRICK_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005a6894, function_type: PhantomData};
    pub const DO_KEEPER_EVENT_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32)> = FunctionDef{address: 0x005a6d3b, function_type: PhantomData};
    pub const VALIDATE_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x005a6d70, function_type: PhantomData};
    pub const SEND_EVENT_TO_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32)> = FunctionDef{address: 0x005a6e46, function_type: PhantomData};
    pub const SEND_EVENT_GENERIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005a6f37, function_type: PhantomData};
    pub const STOP_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a85e9, function_type: PhantomData};
    pub const CALCULATE_PERCENT_ADJUSTMENT: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a898f, function_type: PhantomData};
    pub const CALCULATE_REST_BONUS: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a89d9, function_type: PhantomData};
    pub const SEND_SHOW_ENDED_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a89f4, function_type: PhantomData};
    pub const CALCULATE_SATISFACTION_PERCENT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a8a1d, function_type: PhantomData};
    pub const CLEAR_UNIT_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a8a93, function_type: PhantomData};
    pub const REINIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a8b25, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00604d36, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00612c6e, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00612c8c, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00612c91, function_type: PhantomData};
    pub const ABORT_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00612d20, function_type: PhantomData};
    pub const ABORT_CURRENT_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> bool> = FunctionDef{address: 0x00612d38, function_type: PhantomData};
}

// ZTShowInfo class functions
pub mod ztshowinfo {
    use super::*;

    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046d779, function_type: PhantomData};
    pub const VALIDATE_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0046e5bc, function_type: PhantomData};
    pub const ADD_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> bool> = FunctionDef{address: 0x0046e8b5, function_type: PhantomData};
    pub const SET_ADMISSION: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32, u32)> = FunctionDef{address: 0x0046ec56, function_type: PhantomData};
    pub const CREATE_DEFAULT_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0046eeed, function_type: PhantomData};
    pub const REMOVE_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0046f020, function_type: PhantomData};
    pub const ADD_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00473447, function_type: PhantomData};
    pub const GET_SHOW_SPECIES_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x00473661, function_type: PhantomData};
    pub const GET_MONTHS_OPERATING: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x00474d1f, function_type: PhantomData};
    pub const GET_AVERAGE_RECEIPTS: FunctionDef<unsafe extern "fastcall" fn(*const f32, i32) -> *const f32> = FunctionDef{address: 0x00474e4a, function_type: PhantomData};
    pub const GET_AVERAGE_ATTENDANCE: FunctionDef<unsafe extern "fastcall" fn(i32) -> i32> = FunctionDef{address: 0x00474e76, function_type: PhantomData};
    pub const GET_AVERAGE_UPKEEP: FunctionDef<unsafe extern "fastcall" fn(*const f32, i32) -> *const f32> = FunctionDef{address: 0x00474ea0, function_type: PhantomData};
    pub const GET_ADMISSION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> f32> = FunctionDef{address: 0x00474f67, function_type: PhantomData};
    pub const UPDATE_FROM_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00484ec8, function_type: PhantomData};
    pub const CALCULATE_ALL_FROM_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048a1d7, function_type: PhantomData};
    pub const ENTER_NEW_MONTH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0048b57e, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x004c978e, function_type: PhantomData};
    pub const SET_SHOW_FREQUENCY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004cc86a, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004cc890, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f28f6, function_type: PhantomData};
    pub const RECALCULATE_SCHEDULE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x004f2947, function_type: PhantomData};
    pub const GET_SCHEDULED_SHOW_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059dff6, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059e725, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059e8aa, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0059e8c7, function_type: PhantomData};
    pub const CLEANUP_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0059e96e, function_type: PhantomData};
    pub const GET_NUM_UNITS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x0059eaad, function_type: PhantomData};
    pub const GET_SCHEDULED_SHOW_KEEPER_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059efc8, function_type: PhantomData};
    pub const SEND_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x0059f013, function_type: PhantomData};
    pub const HAS_KEEPER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0059f07c, function_type: PhantomData};
    pub const IS_READY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059f94c, function_type: PhantomData};
    pub const IS_STOPPED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059f969, function_type: PhantomData};
    pub const IS_STARTED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059fa05, function_type: PhantomData};
    pub const GET_SHOW_UNIT_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i32> = FunctionDef{address: 0x005a20ae, function_type: PhantomData};
    pub const CHECK_UNIT_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x005a41e4, function_type: PhantomData};
    pub const CHECK_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x005a4215, function_type: PhantomData};
    pub const GATHER_UNITS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x005a437d, function_type: PhantomData};
    pub const CHECK_PENDING_SCRIPTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a876a, function_type: PhantomData};
    pub const INCREMENT_RECEIPTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x005a95be, function_type: PhantomData};
    pub const INCREMENT_ATTENDANCE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005a9826, function_type: PhantomData};
    pub const NEEDS_KEEPER: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x005a99f1, function_type: PhantomData};
    pub const ADD_UNIT_TO_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x005a9a48, function_type: PhantomData};
    pub const ADD_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x005a9c81, function_type: PhantomData};
    pub const REMOVE_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const i32)> = FunctionDef{address: 0x005a9c96, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005aad53, function_type: PhantomData};
    pub const SET_SHOW_INFO_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> bool> = FunctionDef{address: 0x005ab8c3, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00610052, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00610076, function_type: PhantomData};
}

// ZTShowMgr class functions
pub mod ztshowmgr {
    use super::*;

    pub const GET_SHOW_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> *const u32> = FunctionDef{address: 0x0041ebfd, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00434e1e, function_type: PhantomData};
    pub const REGISTER_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0046e89c, function_type: PhantomData};
    pub const UNREGISTER_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00473120, function_type: PhantomData};
    pub const GET_SHOW_SCRIPT_ITEMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u8)> = FunctionDef{address: 0x004755d1, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00479fa4, function_type: PhantomData};
    pub const ENTER_NEW_MONTH: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004842a2, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x004c6f54, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x0051f411, function_type: PhantomData};
    pub const INIT_SHOW_PARAMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0051f59b, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0051f73a, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x0057dd9d, function_type: PhantomData};
    pub const IS_DOING_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> bool> = FunctionDef{address: 0x0059eb6e, function_type: PhantomData};
    pub const IS_SHOW_SCRIPT_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u16) -> u8> = FunctionDef{address: 0x0059fab2, function_type: PhantomData};
    pub const GET_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x005a25b7, function_type: PhantomData};
    pub const GET_SCRIPT_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u16> = FunctionDef{address: 0x005a2665, function_type: PhantomData};
    pub const UNREGISTER_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, *const u32, bool) -> bool> = FunctionDef{address: 0x005aaa95, function_type: PhantomData};
    pub const REGISTER_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> bool> = FunctionDef{address: 0x005abb26, function_type: PhantomData};
}

// ZTShowScript class functions
pub mod ztshowscript {
    use super::*;

    pub const ADD_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, [u8; 0x7c]) -> u32> = FunctionDef{address: 0x0046cdd4, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046cf97, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00472f62, function_type: PhantomData};
    pub const CLEAR_ALL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00475c0f, function_type: PhantomData};
    pub const SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0059e275, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool) -> *const u32> = FunctionDef{address: 0x0059f837, function_type: PhantomData};
    pub const GET_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x005a2555, function_type: PhantomData};
    pub const GET_ITEM_BY_TRICK_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x005a25eb, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061c812, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0061c825, function_type: PhantomData};
    pub const REMOVE_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x0061c8f0, function_type: PhantomData};
}

// ZTShowScriptItem class functions
pub mod ztshowscriptitem {
    use super::*;

    pub const LOAD_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046d2d7, function_type: PhantomData};
    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004b9024, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004b91d6, function_type: PhantomData};
    pub const LOAD_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> bool> = FunctionDef{address: 0x004b9690, function_type: PhantomData};
    pub const LOAD_TAIL_0X4B9A30: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004b9a30, function_type: PhantomData};
    pub const LOAD_TAIL_0X5EE80A: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u8, u32, u32) -> u32> = FunctionDef{address: 0x005ee80a, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061c43a, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0061c471, function_type: PhantomData};
}

// ZTShowScriptMgr class functions
pub mod ztshowscriptmgr {
    use super::*;

    pub const REGISTER_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0046e774, function_type: PhantomData};
    pub const UNREGISTER_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00472fb8, function_type: PhantomData};
    pub const GET_SHOW_SCRIPT_ITEMS: FunctionDef<unsafe extern "stdcall" fn(*const u32, u32)> = FunctionDef{address: 0x00475505, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x00479f44, function_type: PhantomData};
    pub const CLEAR_ALL_SCRIPTS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004c6e1f, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x004c6ebd, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0051f7b7, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057dd6c, function_type: PhantomData};
    pub const GET_SCRIPT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x0059e216, function_type: PhantomData};
}

// ZTShowScriptState class functions
pub mod ztshowscriptstate {
    use super::*;

    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046e226, function_type: PhantomData};
    pub const GET_NUM_ITEMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a218f, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x005a4075, function_type: PhantomData};
    pub const SET_NEXT_ITEM_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16) -> u32> = FunctionDef{address: 0x005a6778, function_type: PhantomData};
    pub const SET_NEXT_ITEM_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a67d0, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061c938, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0061c95c, function_type: PhantomData};
}

// ZTShowState class functions
pub mod ztshowstate {
    use super::*;

    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0046de22, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004cc9c6, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059f72f, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a8b3e, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00612d89, function_type: PhantomData};
}

// ZTShowUnitTypeInfo class functions
pub mod ztshowunittypeinfo {
    use super::*;

    pub const CONSTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005abd76, function_type: PhantomData};
    pub const CONSTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x005abf62, function_type: PhantomData};
}

// ZTSoundscape class functions
pub mod ztsoundscape {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32)> = FunctionDef{address: 0x004352dd, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x005003e2, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, *const u8, *const u8)> = FunctionDef{address: 0x005922fd, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x00592596, function_type: PhantomData};
}

// ZTSpecies class functions
pub mod ztspecies {
    use super::*;

    pub const IS_SPECIAL_DUMMY_SPECIES: FunctionDef<unsafe extern "cdecl" fn(i32) -> bool> = FunctionDef{address: 0x00446ce1, function_type: PhantomData};
}

// ZTStaff class functions
pub mod ztstaff {
    use super::*;

    pub const SET_TARGET_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x00416692, function_type: PhantomData};
    pub const CLEAR_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004166c6, function_type: PhantomData};
    pub const DO_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00416781, function_type: PhantomData};
    pub const IS_INVALID_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004167a9, function_type: PhantomData};
    pub const PICK_RANDOM_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> u32> = FunctionDef{address: 0x00423a7e, function_type: PhantomData};
    pub const FOUND_ESCAPED_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00423dae, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x00439c80, function_type: PhantomData};
    pub const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> u32> = FunctionDef{address: 0x00440524, function_type: PhantomData};
    pub const INTO_NEW_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004405b3, function_type: PhantomData};
    pub const DO_CONDITIONALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00440602, function_type: PhantomData};
    pub const IS_HABITAT_ASSIGNED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004467ec, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00449ed0, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00455370, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00457a0c, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00457a83, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004586f6, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004795f9, function_type: PhantomData};
    pub const ADD_INVALID_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004a97ed, function_type: PhantomData};
    pub const DROP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e766a, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9d09, function_type: PhantomData};
    pub const CLEAR_ASSIGNED_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005017ac, function_type: PhantomData};
    pub const REMOVE_ASSIGNED_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0050c884, function_type: PhantomData};
    pub const DONE_CAPTURE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050d3e0, function_type: PhantomData};
    pub const FORCE_UIUPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0058c78e, function_type: PhantomData};
    pub const REASSIGN_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00595237, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x005952dc, function_type: PhantomData};
    pub const ASSIGN_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005a168f, function_type: PhantomData};
    pub const GET_MONTHLY_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x005ad1e8, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00610f71, function_type: PhantomData};
    pub const DRAW_AIINFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32)> = FunctionDef{address: 0x00610f8f, function_type: PhantomData};
    pub const GET_RANDOM_ASSIGNED_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061101d, function_type: PhantomData};
    pub const REMOVE_ASSIGNED_HABITAT_AT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00611058, function_type: PhantomData};
    pub const GET_ASSIGNED_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0061108f, function_type: PhantomData};
    pub const ADD_INVALID_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x006110b6, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061122a, function_type: PhantomData};
    pub const GET_GOAL_TEXT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0061122f, function_type: PhantomData};
}

// ZTStaffType class functions
pub mod ztstafftype {
    use super::*;

    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040fe86, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa5ae, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c3081, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> bool> = FunctionDef{address: 0x004c3783, function_type: PhantomData};
    pub const GET_ANIM_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x004f1d84, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0051b581, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051bd29, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057ca11, function_type: PhantomData};
    pub const GET_SOUND_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0058c7de, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x006112b5, function_type: PhantomData};
    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006112d3, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006112d9, function_type: PhantomData};
}

// ZTTankExhibit class functions
pub mod zttankexhibit {
    use super::*;

    pub const GET_WATER_LEVEL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004110fd, function_type: PhantomData};
    pub const GET_TANK_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00411111, function_type: PhantomData};
    pub const IS_PURE_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004111a9, function_type: PhantomData};
    pub const IS_EXTREMELY_MURKY_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00411254, function_type: PhantomData};
    pub const SET_BASE_TERRAIN_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00458bea, function_type: PhantomData};
    pub const REMOVE_ILLEGAL_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, bool) -> bool> = FunctionDef{address: 0x00458c2b, function_type: PhantomData};
    pub const SET_BASE_LEVEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00458c6a, function_type: PhantomData};
    pub const GET_ALL_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x004599a0, function_type: PhantomData};
    pub const UPDATE_TANK_WALL_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00459ab2, function_type: PhantomData};
    pub const UPDATE_ADJUSTMENT_COSTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00459b19, function_type: PhantomData};
    pub const FILL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00459d94, function_type: PhantomData};
    pub const CHECK_ENTITIES_FOR_FILL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00459e09, function_type: PhantomData};
    pub const CAN_BE_IN_TANK: FunctionDef<unsafe extern "stdcall" fn(u32) -> u8> = FunctionDef{address: 0x00459f52, function_type: PhantomData};
    pub const SET_IS_NOT_SHOW_EXHIBIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045b7ec, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool, bool) -> *const u32> = FunctionDef{address: 0x0045b92f, function_type: PhantomData};
    pub const LEVEL_ALL_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045bbbb, function_type: PhantomData};
    pub const UPDATE_TANK_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045bc0f, function_type: PhantomData};
    pub const ADD_TANK_WALL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0045ca13, function_type: PhantomData};
    pub const CLEAR_WALL_VECTOR: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0045ca92, function_type: PhantomData};
    pub const IS_ILLEGAL_ENTITY: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x0045da65, function_type: PhantomData};
    pub const GET_ILLEGAL_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, i32)> = FunctionDef{address: 0x0045da8b, function_type: PhantomData};
    pub const LOAD_PROPERTIES: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00463a0e, function_type: PhantomData};
    pub const CONFIRM_SELL_OFF: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x00485aa7, function_type: PhantomData};
    pub const RECLAIM_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00487a63, function_type: PhantomData};
    pub const REMOVE_HABITAT_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00487ae3, function_type: PhantomData};
    pub const ADD_HABITAT_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x00487b19, function_type: PhantomData};
    pub const SET_WATER_PURITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0049340d, function_type: PhantomData};
    pub const IS_RIGHT_SALINITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004936df, function_type: PhantomData};
    pub const GET_WATER_PURITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00493bcb, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0049625f, function_type: PhantomData};
    pub const REMOVE_DEAD_SPARKLES: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004962fb, function_type: PhantomData};
    pub const ADD_RANDOM_SPARKLE: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00496382, function_type: PhantomData};
    pub const VALIDATE_FILTER_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00498026, function_type: PhantomData};
    pub const GET_PLATFORM_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x00499cfa, function_type: PhantomData};
    pub const GET_LADDER_BASE_OUTSIDE_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x00499e80, function_type: PhantomData};
    pub const GET_LADDER_TOP_OUTSIDE_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x00499f95, function_type: PhantomData};
    pub const GET_LADDER_BASE_INSIDE_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x0049b1cc, function_type: PhantomData};
    pub const GET_LADDER_TOP_INSIDE_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x0049b231, function_type: PhantomData};
    pub const CLEAN_WATER_AMOUNT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0049bd60, function_type: PhantomData};
    pub const GET_COST_TO_CHANGE_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32) -> f32> = FunctionDef{address: 0x004ef687, function_type: PhantomData};
    pub const REMOVE_OWNED_TRANSIENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00505099, function_type: PhantomData};
    pub const REMOVE_ALL_SPARKLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005050e2, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00505148, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x00505293, function_type: PhantomData};
    pub const SET_WATER_CLEAN: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x005052b1, function_type: PhantomData};
    pub const REMOVE_ALL_SPARKLES_BY_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005052bd, function_type: PhantomData};
    pub const SET_IS_SHOW_EXHIBIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ab683, function_type: PhantomData};
    pub const SET_WATER_LEVEL: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005ae565, function_type: PhantomData};
    pub const REMOVE_WATER_RIPPLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae615, function_type: PhantomData};
    pub const GET_MIN_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005af226, function_type: PhantomData};
    pub const SET_TANK_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005af39e, function_type: PhantomData};
    pub const DO_DEPTH_SUITABILITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005af4b9, function_type: PhantomData};
    pub const ADD_WATER_RIPPLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005af78f, function_type: PhantomData};
    pub const ADD_WATER_RIPPLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const u32)> = FunctionDef{address: 0x005af81a, function_type: PhantomData};
    pub const IS_MURKY_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005b320b, function_type: PhantomData};
    pub const IS_VERY_MURKY_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005b32c7, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00606398, function_type: PhantomData};
    pub const SET_SALINITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x0060644b, function_type: PhantomData};
    pub const DRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x006064ed, function_type: PhantomData};
    pub const CHECK_ENTITIES_FOR_DRAIN: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0060656e, function_type: PhantomData};
    pub const RESTORE_OWNED_TRANSIENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x006066eb, function_type: PhantomData};
}

// ZTTankFilter class functions
pub mod zttankfilter {
    use super::*;

    pub const SET_CURRENT_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045d234, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0045d384, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0045d468, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0045d55f, function_type: PhantomData};
    pub const RESET_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0047e864, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00497e0f, function_type: PhantomData};
    pub const START_APPROPRIATE_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00497f5c, function_type: PhantomData};
    pub const UPDATE_SOUND_VOLUMES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00497fb2, function_type: PhantomData};
    pub const IS_STILL_ATTACHED: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0049805c, function_type: PhantomData};
    pub const START_HEALTHY_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004980be, function_type: PhantomData};
    pub const STOP_ALL_SOUNDS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00498270, function_type: PhantomData};
    pub const VERIFY_BUBBLES_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049bbe7, function_type: PhantomData};
    pub const FILTER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049be17, function_type: PhantomData};
    pub const CHARGE_UPKEEP: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049bec7, function_type: PhantomData};
    pub const ADD_BUBBLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049bf25, function_type: PhantomData};
    pub const START_DECAYED_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004a7a38, function_type: PhantomData};
    pub const REMOVE_BUBBLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004fb151, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00505425, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005054a0, function_type: PhantomData};
    pub const CHECK_CAN_PLACE: FunctionDef<unsafe extern "stdcall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x005054f6, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0050558c, function_type: PhantomData};
    pub const GET_SELL_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0050c961, function_type: PhantomData};
    pub const SET_HEALTHY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00595c8e, function_type: PhantomData};
    pub const SERVICE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00595cad, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x005afba6, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00615b31, function_type: PhantomData};
    pub const SET_DECAYED: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00615c00, function_type: PhantomData};
    pub const SET_BROKEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00615c0f, function_type: PhantomData};
    pub const DECAY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00615c29, function_type: PhantomData};
}

// ZTTankFilterType class functions
pub mod zttankfiltertype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0040210c, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0041113b, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0045d893, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa825, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004c44aa, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0051d8b0, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051de26, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057d29e, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057d2bc, function_type: PhantomData};
    pub const CHANGE_CHARACTERISTIC: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, u32)> = FunctionDef{address: 0x0059b849, function_type: PhantomData};
}

// ZTTankHeightMode class functions
pub mod zttankheightmode {
    use super::*;

    pub const ACTIVATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00489d80, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00489e38, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00489e6c, function_type: PhantomData};
    pub const ADJUST_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x00489efc, function_type: PhantomData};
    pub const CAN_AFFORD: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x00489f53, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x00489fc3, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00489fcd, function_type: PhantomData};
    pub const CHECK_HIT_TEST: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004fb5ab, function_type: PhantomData};
    pub const CHECK_PORTAL_HIT: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> u32> = FunctionDef{address: 0x004fb5ce, function_type: PhantomData};
    pub const GET_MOUSE_POS: FunctionDef<unsafe extern "stdcall" fn(*const i32)> = FunctionDef{address: 0x004fb8fe, function_type: PhantomData};
    pub const GET_HIT_BUFFER: FunctionDef<unsafe extern "stdcall" fn(i32) -> i32> = FunctionDef{address: 0x004fb95b, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005026ed, function_type: PhantomData};
    pub const HANDLE_CHAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0061932b, function_type: PhantomData};
    pub const VF_RETURN0_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32) -> u32> = FunctionDef{address: 0x00619330, function_type: PhantomData};
    pub const VF_RETURN0_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x0061946d, function_type: PhantomData};
}

// ZTTankWall class functions
pub mod zttankwall {
    use super::*;

    pub const IS_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00411134, function_type: PhantomData};
    pub const SET_IMAGES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044a8b1, function_type: PhantomData};
    pub const UPDATE_MIXER_FACING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0044aadb, function_type: PhantomData};
    pub const SET_WALL_HEIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0044ac6e, function_type: PhantomData};
    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0044ac9c, function_type: PhantomData};
    pub const SET_IS_COMBINED_CONNECTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00458b9f, function_type: PhantomData};
    pub const SET_GATE_MIXERS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00458bc4, function_type: PhantomData};
    pub const SET_MIDDLE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00459fdf, function_type: PhantomData};
    pub const SET_RIGHT_EDGE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045a409, function_type: PhantomData};
    pub const SET_LEFT_EDGE_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045a833, function_type: PhantomData};
    pub const SET_BOTH_EDGES_FENCE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045afed, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0045cd8d, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0045ce3d, function_type: PhantomData};
    pub const MORPH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x004868a9, function_type: PhantomData};
    pub const DRAW: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00492bd9, function_type: PhantomData};
    pub const UPDATE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00492cf2, function_type: PhantomData};
    pub const DRAW_PLATFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, i32, i32, *const u32)> = FunctionDef{address: 0x00495007, function_type: PhantomData};
    pub const SET_IS_OPEN_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool)> = FunctionDef{address: 0x0059ea94, function_type: PhantomData};
    pub const SET_PORTAL_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0059f39e, function_type: PhantomData};
    pub const START_PORTAL_CLOSE_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a333b, function_type: PhantomData};
    pub const START_PORTAL_OPEN_SOUND: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a35e1, function_type: PhantomData};
    pub const SET_IS_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x005aa9ed, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x005ae7a0, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x005ae9e4, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00605b38, function_type: PhantomData};
    pub const IS_OPEN_PORTAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00605b87, function_type: PhantomData};
}

// ZTTankWallDrawRecord class functions
pub mod zttankwalldrawrecord {
    use super::*;

    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0044ad3b, function_type: PhantomData};
}

// ZTTankWallType class functions
pub mod zttankwalltype {
    use super::*;

    pub const GET_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00402106, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004110db, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0045cd6b, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004aa7e4, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004c2c4d, function_type: PhantomData};
    pub const LOAD_TYPE_MEMBERS: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0051d2fe, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x0051d7dc, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cbe2, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057cc5c, function_type: PhantomData};
}

// ZTTerraformMode class functions
pub mod ztterraformmode {
    use super::*;

    pub const IS_TERRAFORMING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00404fd2, function_type: PhantomData};
    pub const SET_TERRAFORM_BRUSH_SIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004497f7, function_type: PhantomData};
    pub const DO_TERRAFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x004819b4, function_type: PhantomData};
    pub const UNHILITE_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d9d8f, function_type: PhantomData};
    pub const UNHIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d9db8, function_type: PhantomData};
    pub const COMMIT_TERRAFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004da252, function_type: PhantomData};
    pub const EXIT_OVERRIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004da3bd, function_type: PhantomData};
    pub const ACTIVATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004da485, function_type: PhantomData};
    pub const CHECK_MOUSE_OVER_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004dc07d, function_type: PhantomData};
    pub const HANDLE_MOUSE_MOVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004dc202, function_type: PhantomData};
    pub const HILITE_HABITATS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004dc362, function_type: PhantomData};
    pub const HIGHLIGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004dc468, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_UP: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004dc588, function_type: PhantomData};
    pub const HANDLE_LEFT_BUTTON_DOWN: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32) -> u32> = FunctionDef{address: 0x004dc5ba, function_type: PhantomData};
    pub const DO_TERRAIN_PAINT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, bool)> = FunctionDef{address: 0x004dce9a, function_type: PhantomData};
    pub const CANCEL_CURRENT_OPERATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004de48e, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0052043a, function_type: PhantomData};
    pub const CANCEL_DRAG: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00619335, function_type: PhantomData};
    pub const CANCEL_TERRAFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x00619368, function_type: PhantomData};
}

// ZTThought class functions
pub mod ztthought {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, i32, i32, i32) -> *const u32> = FunctionDef{address: 0x00423043, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a234, function_type: PhantomData};
    pub const GET_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004edbfc, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00594e63, function_type: PhantomData};
    pub const POPULATE: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0061a5d0, function_type: PhantomData};
}

// ZTThoughtMgr class functions
pub mod ztthoughtmgr {
    use super::*;

    pub const ADD_THOUGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0042311a, function_type: PhantomData};
    pub const REMOVE_THOUGHTS_BY_OBJECT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x00427779, function_type: PhantomData};
    pub const INSTANTIATE: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> *const i16> = FunctionDef{address: 0x004649aa, function_type: PhantomData};
    pub const GET_THOUGHTS_BY_OBJECT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x00467b37, function_type: PhantomData};
    pub const GET_THOUGHTS_BY_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0046863a, function_type: PhantomData};
    pub const GET_THOUGHTS_BY_THINKER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, i32) -> *const i32> = FunctionDef{address: 0x0046a7c8, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047a1a2, function_type: PhantomData};
    pub const REMOVE_THOUGHTS_BY_THINKER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004fa377, function_type: PhantomData};
    pub const REMOVE_THOUGHTS_BY_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i8)> = FunctionDef{address: 0x004ffe56, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057d815, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057d852, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x0059435b, function_type: PhantomData};
    pub const POPULATE_THOUGHTS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0060aced, function_type: PhantomData};
}

// ZTUI class functions
pub mod ztui {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a281, function_type: PhantomData};
    pub const CLICK_CONTINUE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00485c7e, function_type: PhantomData};
    pub const REINIT_ON_LOAD: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c735c, function_type: PhantomData};
    pub const REINIT_ON_LOAD_TAIL_0X4C740A: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c740a, function_type: PhantomData};
    pub const SHOW_GAME_OPTS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004d81b8, function_type: PhantomData};
    pub const EXIT_APP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00501224, function_type: PhantomData};
    pub const DESTROY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00504346, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051275a, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00514daa, function_type: PhantomData};
    pub const HIDE_GAME_OPTS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b14c5, function_type: PhantomData};
}

// ZTUI::animalinfo class functions
pub mod ztui_animalinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a76f, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00427996, function_type: PhantomData};
    pub const SET_ANIMAL_VISIBLE: FunctionDef<unsafe extern "cdecl" fn(*const u32, i8)> = FunctionDef{address: 0x0043f0c5, function_type: PhantomData};
    pub const SET_ANIMAL_ESCAPED: FunctionDef<unsafe extern "cdecl" fn(*const u32, bool)> = FunctionDef{address: 0x00440a27, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ee5a3, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ee820, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515f1f, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005198f4, function_type: PhantomData};
    pub const SET_CAN_SELL: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x00592fe3, function_type: PhantomData};
    pub const SET_ANIMAL_DYING: FunctionDef<unsafe extern "cdecl" fn(*const u32, i8)> = FunctionDef{address: 0x005a55f6, function_type: PhantomData};
    pub const UNFOLLOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618c47, function_type: PhantomData};
}

// ZTUI::buya class functions
pub mod ztui_buya {
    use super::*;

    pub const UPDATE_DISPLAY_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004eb68b, function_type: PhantomData};
    pub const CLEAR_SELECTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f0a84, function_type: PhantomData};
    pub const GET_INFO_PLAQUE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004f187a, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515b78, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051a2c9, function_type: PhantomData};
}

// ZTUI::buyh class functions
pub mod ztui_buyh {
    use super::*;

    pub const REFRESH: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0044bb5f, function_type: PhantomData};
    pub const UPDATE_DISPLAY_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004eb56a, function_type: PhantomData};
    pub const CLEAR_SELECTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f0a49, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051611c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00519940, function_type: PhantomData};
}

// ZTUI::buyobj class functions
pub mod ztui_buyobj {
    use super::*;

    pub const UPDATE_DISPLAY_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004eb401, function_type: PhantomData};
    pub const CLEAR_SELECTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f0abf, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515dc5, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051a2e4, function_type: PhantomData};
}

// ZTUI::cbuildinginfo class functions
pub mod ztui_cbuildinginfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "stdcall" fn(u32)> = FunctionDef{address: 0x0041a34c, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004741de, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00488e4c, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051503f, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058b735, function_type: PhantomData};
}

// ZTUI::colorreplace class functions
pub mod ztui_colorreplace {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00513a12, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516ce2, function_type: PhantomData};
}

// ZTUI::credits class functions
pub mod ztui_credits {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a430, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00514d72, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516e9f, function_type: PhantomData};
}

// ZTUI::developer class functions
pub mod ztui_developer {
    use super::*;

    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00517739, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058ed04, function_type: PhantomData};
}

// ZTUI::expansionselect class functions
pub mod ztui_expansionselect {
    use super::*;

    pub const GET_ANY_EXPANSIONS_DISABLED: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x0041eee3, function_type: PhantomData};
    pub const IS_EXPANSION_DISABLED: FunctionDef<unsafe extern "cdecl" fn(i32) -> u8> = FunctionDef{address: 0x0041ef86, function_type: PhantomData};
    pub const DISABLE_EXPANSION_ID: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00457754, function_type: PhantomData};
    pub const GET_EXPANSION_LIST: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004b1d62, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e0f09, function_type: PhantomData};
    pub const SET_EXPANSION_ID: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004f06a5, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516b0a, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00517014, function_type: PhantomData};
    pub const SETUP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005291fb, function_type: PhantomData};
    pub const ENABLE_EXPANSION_ID: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0058f5a9, function_type: PhantomData};
}

// ZTUI::filterinfo class functions
pub mod ztui_filterinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a413, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516aef, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516faa, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0061613c, function_type: PhantomData};
}

// ZTUI::gameopts class functions
pub mod ztui_gameopts {
    use super::*;

    pub const LOAD_IN_PROGRESS: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x0040f586, function_type: PhantomData};
    pub const LOAD_FILE: FunctionDef<unsafe extern "cdecl" fn(*const u8) -> u32> = FunctionDef{address: 0x00453000, function_type: PhantomData};
    pub const SAVE_GAME: FunctionDef<unsafe extern "stdcall" fn() -> bool> = FunctionDef{address: 0x004769ac, function_type: PhantomData};
    pub const GET_ERROR_STRING_ID: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004a0a1c, function_type: PhantomData};
    pub const START_NEW_GAME: FunctionDef<unsafe extern "cdecl" fn(*const i8, i32)> = FunctionDef{address: 0x004ca15d, function_type: PhantomData};
    pub const START_NEW_GAME_TAIL_0X4CA30E: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ca30e, function_type: PhantomData};
    pub const TRIGGER_LOAD: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cb9fa, function_type: PhantomData};
    pub const LOAD_GAME: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004cc0d7, function_type: PhantomData};
    pub const CHECK_VIDEO_OPTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004d7e4d, function_type: PhantomData};
    pub const STOP_GAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00501dfb, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005164c3, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00518375, function_type: PhantomData};
    pub const RETURN_TO_MAIN: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0059c339, function_type: PhantomData};
}

// ZTUI::gamescrn class functions
pub mod ztui_gamescrn {
    use super::*;

    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051595d, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00519b19, function_type: PhantomData};
}

// ZTUI::general class functions
pub mod ztui_general {
    use super::*;

    pub const GET_MAPVIEW: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004017e5, function_type: PhantomData};
    pub const UPDATE_DISPLAY_LISTS: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x0040d37f, function_type: PhantomData};
    pub const GET_SELECTED_ENTITY: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00410f84, function_type: PhantomData};
    pub const HIDE_MISC_PANELS: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00443af8, function_type: PhantomData};
    pub const DESELECT_BULLDOZER: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00443b60, function_type: PhantomData};
    pub const HIDE_PLAQUES: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0044410c, function_type: PhantomData};
    pub const REMOVE_SELECTED_ENTITY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0048d052, function_type: PhantomData};
    pub const HIDE_INFO_PANELS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b2355, function_type: PhantomData};
    pub const SET_TEMP_ENTITY_ROTATION: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004df56d, function_type: PhantomData};
    pub const ENTITY_TYPE_IS_DISPLAYED: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i8, *const i8) -> bool> = FunctionDef{address: 0x004e8cc8, function_type: PhantomData};
    pub const CONVERT_AND_EDIT_ENTITY_TYPE_VECTOR: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32, *const i32, i32, *const i8, *const i8) -> *const u32> = FunctionDef{address: 0x004ea04f, function_type: PhantomData};
    pub const SET_SELECTED_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const u32, i8)> = FunctionDef{address: 0x004ef75b, function_type: PhantomData};
    pub const GET_INFO_IMAGE_NAME: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x004f85d2, function_type: PhantomData};
    pub const ARE_PLAQUES_SHOWN: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x004f9729, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00519d24, function_type: PhantomData};
    pub const COUNT_PANELS_SHOWN: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x0059c8e3, function_type: PhantomData};
    pub const HIDE_OBJECT_PANELS: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x005b135b, function_type: PhantomData};
    pub const HIDE_MULTI_PANELS: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x005b1426, function_type: PhantomData};
    pub const HIDE_ALL_LAYOUTS: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x005b14a4, function_type: PhantomData};
    pub const FORMAT_DOUBLE_ARG: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32, *const i8, *const i8) -> *const c_void> = FunctionDef{address: 0x006069e8, function_type: PhantomData};
}

// ZTUI::guestinfo class functions
pub mod ztui_guestinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a78a, function_type: PhantomData};
    pub const SET_GUEST_VISIBLE: FunctionDef<unsafe extern "cdecl" fn(*const u32, i8)> = FunctionDef{address: 0x0042a9fa, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00431712, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0046aa50, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b2afd, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051607c, function_type: PhantomData};
    pub const UNFOLLOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618b0c, function_type: PhantomData};
}

// ZTUI::habitatinfo class functions
pub mod ztui_habitatinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a384, function_type: PhantomData};
    pub const ADD_HABITAT: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0044e48a, function_type: PhantomData};
    pub const SELECT_TANK_BUTTON: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00468b9d, function_type: PhantomData};
    pub const REMOVE_SELECTION: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004a0932, function_type: PhantomData};
    pub const SET_SELECTION: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004ee7fe, function_type: PhantomData};
    pub const REMOVE_HABITAT: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0050c715, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051512d, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005191b7, function_type: PhantomData};
    pub const SET_HABITAT: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0058b5ce, function_type: PhantomData};
    pub const SET_TANK_BUTTON_ENABLED: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x0058b5f2, function_type: PhantomData};
    pub const REFILL_HABITAT_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005aeb82, function_type: PhantomData};
    pub const REMOVE_ALL_HABITATS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b1244, function_type: PhantomData};
    pub const GET_ICON_NAME: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> *const u8> = FunctionDef{address: 0x005b3149, function_type: PhantomData};
}

// ZTUI::heliinfo class functions
pub mod ztui_heliinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a3f3, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0048cd7a, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0050f5fc, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516f07, function_type: PhantomData};
}

// ZTUI::help class functions
pub mod ztui_help {
    use super::*;

    pub const SHOW: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x00484a32, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b2972, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00513512, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516d65, function_type: PhantomData};
}

// ZTUI::hirestaff class functions
pub mod ztui_hirestaff {
    use super::*;

    pub const CLEAR_SELECTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c7486, function_type: PhantomData};
    pub const HIDE_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e664a, function_type: PhantomData};
    pub const HIDE_INFO_LABELS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e66bf, function_type: PhantomData};
    pub const SET_COST: FunctionDef<unsafe extern "cdecl" fn(f32)> = FunctionDef{address: 0x004e6a92, function_type: PhantomData};
    pub const SORT_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e6ef3, function_type: PhantomData};
    pub const RANDOMIZE_SEX: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e770d, function_type: PhantomData};
    pub const UPDATE_DISPLAY_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004eb4cd, function_type: PhantomData};
    pub const GET_INFO_PLAQUE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004f188a, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515236, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00519976, function_type: PhantomData};
}

// ZTUI::infoplaque class functions
pub mod ztui_infoplaque {
    use super::*;

    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004440d6, function_type: PhantomData};
    pub const SET_ANIMAL: FunctionDef<unsafe extern "cdecl" fn(i32, i8)> = FunctionDef{address: 0x00483157, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00517609, function_type: PhantomData};
}

// ZTUI::keeperinfo class functions
pub mod ztui_keeperinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a331, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004440f1, function_type: PhantomData};
    pub const SET_ANIMAL: FunctionDef<unsafe extern "cdecl" fn(*const u32, bool)> = FunctionDef{address: 0x004831b2, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00483714, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051763a, function_type: PhantomData};
}

// ZTUI::main class functions
pub mod ztui_main {
    use super::*;

    pub const SET_MONEY_TEXT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0040ee3d, function_type: PhantomData};
    pub const SET_ANIMAL_RATING: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0041d08b, function_type: PhantomData};
    pub const SET_GUEST_RATING: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0041d15d, function_type: PhantomData};
    pub const SET_ZOO_RATING: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0041d22f, function_type: PhantomData};
    pub const SET_DATE_TEXT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0041d565, function_type: PhantomData};
    pub const CLEAR_SELECTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c77bb, function_type: PhantomData};
    pub const SET_BULLDOZER_ENABLED: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x004da045, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515979, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00519c1b, function_type: PhantomData};
    pub const PAUSE_GAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0059c6b8, function_type: PhantomData};
    pub const UNPAUSE_GAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0059c7a9, function_type: PhantomData};
}

// ZTUI::mapselect class functions
pub mod ztui_mapselect {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00513105, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516db1, function_type: PhantomData};
}

// ZTUI::messagebox class functions
pub mod ztui_messagebox {
    use super::*;

    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051766b, function_type: PhantomData};
}

// ZTUI::multianimal class functions
pub mod ztui_multianimal {
    use super::*;

    pub const FORCE_UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00418c35, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a2fb, function_type: PhantomData};
    pub const ADD_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x00453b38, function_type: PhantomData};
    pub const SET_SELECTION: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004ee4c9, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004fe43a, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515503, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00519aba, function_type: PhantomData};
}

// ZTUI::multiguest class functions
pub mod ztui_multiguest {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a316, function_type: PhantomData};
    pub const ADD_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x004f5eb2, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const u32, bool)> = FunctionDef{address: 0x004fa3a1, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051560c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051981b, function_type: PhantomData};
    pub const SET_SELECTION: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x005b0199, function_type: PhantomData};
}

// ZTUI::multistaff class functions
pub mod ztui_multistaff {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a39f, function_type: PhantomData};
    pub const ADD_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x00457f81, function_type: PhantomData};
    pub const SET_SELECTION: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0047158c, function_type: PhantomData};
    pub const REMOVE_ENTITY: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x00501f2b, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005156fa, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051987a, function_type: PhantomData};
}

// ZTUI::ncbuildinginfo class functions
pub mod ztui_ncbuildinginfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a367, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00515854, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005198d9, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058ff06, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006183ff, function_type: PhantomData};
}

// ZTUI::objective class functions
pub mod ztui_objective {
    use super::*;

    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516ed0, function_type: PhantomData};
}

// ZTUI::rescon class functions
pub mod ztui_rescon {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a3ba, function_type: PhantomData};
    pub const UPDATE_DISPLAY_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004eb3f7, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00514f6c, function_type: PhantomData};
}

// ZTUI::scenario class functions
pub mod ztui_scenario {
    use super::*;

    pub const START_SCENARIO: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x004c9bc9, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051769c, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058ece4, function_type: PhantomData};
    pub const GRAY_OUT_ELEMENT: FunctionDef<unsafe extern "cdecl" fn(i32) -> bool> = FunctionDef{address: 0x005a0ddb, function_type: PhantomData};
    pub const HIDE_ELEMENT: FunctionDef<unsafe extern "cdecl" fn(i32) -> bool> = FunctionDef{address: 0x0061c1bf, function_type: PhantomData};
}

// ZTUI::showpanel class functions
pub mod ztui_showpanel {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a750, function_type: PhantomData};
    pub const UPDATE_AVAILABLE_TRICK_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004522ae, function_type: PhantomData};
    pub const SHOW_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004681b5, function_type: PhantomData};
    pub const FILL_EXHIBIT_INFO_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00468968, function_type: PhantomData};
    pub const SET_EXHIBIT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00468a5b, function_type: PhantomData};
    pub const FILL_EXHIBIT_INFO_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32)> = FunctionDef{address: 0x00474400, function_type: PhantomData};
    pub const SELECT_SHOW_TAB: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00474646, function_type: PhantomData};
    pub const SHOW_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00474684, function_type: PhantomData};
    pub const RECALC_SHOW_STATS: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x00474826, function_type: PhantomData};
    pub const SET_SPECIES: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00474ced, function_type: PhantomData};
    pub const FILL_TRICK_LISTS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004751dc, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005167ca, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051712a, function_type: PhantomData};
    pub const UPDATE_SHOW_TRICK_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0059c2c4, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005a996f, function_type: PhantomData};
}

// ZTUI::staffinfo class functions
pub mod ztui_staffinfo {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a733, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00471813, function_type: PhantomData};
    pub const HIDE_MAINT_CONTROLS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00471831, function_type: PhantomData};
    pub const SHOW_NON_MAINT_CONTROLS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004718c7, function_type: PhantomData};
    pub const HIDE_NON_MAINT_CONTROLS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00472243, function_type: PhantomData};
    pub const SHOW_MAINT_CONTROLS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00472348, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051533f, function_type: PhantomData};
    pub const HIDE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058b750, function_type: PhantomData};
    pub const FORCE_UIUPDATE: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x005b0f93, function_type: PhantomData};
    pub const UNFOLLOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618847, function_type: PhantomData};
}

// ZTUI::staffplaque class functions
pub mod ztui_staffplaque {
    use super::*;

    pub const SET_STAFF: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00481648, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005154b7, function_type: PhantomData};
}

// ZTUI::startup class functions
pub mod ztui_startup {
    use super::*;

    pub const UPATE: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x0041a3d5, function_type: PhantomData};
    pub const TRIGGER_LOAD: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cc606, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00512838, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00514e7e, function_type: PhantomData};
}

// ZTUI::tankmodify class functions
pub mod ztui_tankmodify {
    use super::*;

    pub const SET_TANK: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0046895a, function_type: PhantomData};
    pub const ENABLE: FunctionDef<unsafe extern "cdecl" fn(i32, bool)> = FunctionDef{address: 0x00468fba, function_type: PhantomData};
    pub const SET_SALINITY: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x00468fe4, function_type: PhantomData};
    pub const SHOW: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00469009, function_type: PhantomData};
    pub const HIDE_0: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00469027, function_type: PhantomData};
    pub const ADJUST_TANK_HEIGHT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004691cd, function_type: PhantomData};
    pub const ADJUST_TANK_BASE: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0046937e, function_type: PhantomData};
    pub const HIDE_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516ad7, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516c04, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051706c, function_type: PhantomData};
    pub const FETCH_VALUES_FROM_TANK: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005ae509, function_type: PhantomData};
    pub const DRAIN_TANK: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00611487, function_type: PhantomData};
    pub const FILL_TANK: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x006115f2, function_type: PhantomData};
}

// ZTUI::terraform class functions
pub mod ztui_terraform {
    use super::*;

    pub const SET_MONEY_TEXT: FunctionDef<unsafe extern "cdecl" fn(f32)> = FunctionDef{address: 0x004d9cae, function_type: PhantomData};
    pub const SET_UNIT_COST: FunctionDef<unsafe extern "cdecl" fn(f32)> = FunctionDef{address: 0x004d9dbd, function_type: PhantomData};
    pub const SUSPEND: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004de496, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516318, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0051995b, function_type: PhantomData};
}

// ZTUI::zooitems class functions
pub mod ztui_zooitems {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0041a45b, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00512901, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00516c45, function_type: PhantomData};
}

// ZTUI::zoostatus class functions
pub mod ztui_zoostatus {
    use super::*;

    pub const UPDATE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x00401644, function_type: PhantomData};
    pub const FORCE_UPDATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0041739a, function_type: PhantomData};
    pub const ADD_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00517320, function_type: PhantomData};
    pub const ADD_COMPLETED_RESEARCH: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0058fc10, function_type: PhantomData};
    pub const REMOVE_COMPLETED_RESEARCH: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0059002c, function_type: PhantomData};
}

// ZTUndoBuffer class functions
pub mod ztundobuffer {
    use super::*;

    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i8)> = FunctionDef{address: 0x004f15c8, function_type: PhantomData};
    pub const ADD_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32, u32, *const u32, u32, u32, u32, u32, u32, *const i32, *const u32, i32, i32)> = FunctionDef{address: 0x004f8a1f, function_type: PhantomData};
    pub const REMOVE_ACTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32) -> u32> = FunctionDef{address: 0x004fa670, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00502713, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0060a8f4, function_type: PhantomData};
}

// ZTUnit class functions
pub mod ztunit {
    use super::*;

    pub const VALIDATE_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004102b3, function_type: PhantomData};
    pub const GET_HABITAT_FROM_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0041060e, function_type: PhantomData};
    pub const GET_HABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00410642, function_type: PhantomData};
    pub const GET_ONLY_UNDERWATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00410695, function_type: PhantomData};
    pub const IS_IN_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004106c4, function_type: PhantomData};
    pub const GET_TANK: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> *const i32> = FunctionDef{address: 0x004106dd, function_type: PhantomData};
    pub const GET_FOOTPRINT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> *const u32> = FunctionDef{address: 0x0041070b, function_type: PhantomData};
    pub const GET_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00410764, function_type: PhantomData};
    pub const GET_UNDERWATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00410794, function_type: PhantomData};
    pub const VALIDATE_TANK_POSITION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00410857, function_type: PhantomData};
    pub const HAS_BUILDING_USE_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004108f7, function_type: PhantomData};
    pub const GET_TANK_MODE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00410919, function_type: PhantomData};
    pub const IS_SHOW_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00410f40, function_type: PhantomData};
    pub const IS_ON_WATER: FunctionDef<unsafe extern "fastcall" fn(*const u32) -> bool> = FunctionDef{address: 0x00410fe0, function_type: PhantomData};
    pub const GET_PREDATOR_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x00412259, function_type: PhantomData};
    pub const ADD_TO_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00412c70, function_type: PhantomData};
    pub const SET_TARGET_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool)> = FunctionDef{address: 0x00413342, function_type: PhantomData};
    pub const GET_IDLE_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x0041338a, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00413491, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004135fd, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004136bf, function_type: PhantomData};
    pub const CAN_IGNORE_BLOCKING: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> i8> = FunctionDef{address: 0x004141f3, function_type: PhantomData};
    pub const CLIFFS_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00414728, function_type: PhantomData};
    pub const IS_DOING_SOMETHING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00420f65, function_type: PhantomData};
    pub const FACE_TOWARD_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00426f21, function_type: PhantomData};
    pub const STOP_EVERYTHING: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool, bool, bool)> = FunctionDef{address: 0x004275d8, function_type: PhantomData};
    pub const REMOVE_FROM_MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004277c9, function_type: PhantomData};
    pub const PICK_RANDOM_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> u32> = FunctionDef{address: 0x00428cc9, function_type: PhantomData};
    pub const FIND_NEAREST_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32, *const u32, i32, i32) -> bool> = FunctionDef{address: 0x004290f3, function_type: PhantomData};
    pub const VALIDATE_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const bool, bool) -> *const u32> = FunctionDef{address: 0x0042a5af, function_type: PhantomData};
    pub const DO_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042aa21, function_type: PhantomData};
    pub const FACE_TOWARD_TARGET_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042fa2c, function_type: PhantomData};
    pub const ABORT_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042fa42, function_type: PhantomData};
    pub const RELEASE_PREDATOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00431af4, function_type: PhantomData};
    pub const UPDATE_GOALS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00436109, function_type: PhantomData};
    pub const INTO_NEW_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00436840, function_type: PhantomData};
    pub const GET_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const c_void> = FunctionDef{address: 0x00436954, function_type: PhantomData};
    pub const FIND_PREDATOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> i32> = FunctionDef{address: 0x004369b9, function_type: PhantomData};
    pub const IS_NEED_OR_FUN_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const u32) -> bool> = FunctionDef{address: 0x0043735c, function_type: PhantomData};
    pub const IS_FUN_SATISFIER: FunctionDef<unsafe extern "stdcall" fn(i32, *const u32) -> u32> = FunctionDef{address: 0x004373eb, function_type: PhantomData};
    pub const IS_DOING_SHOW: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00437402, function_type: PhantomData};
    pub const CHECK_PREDATOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, bool) -> i8> = FunctionDef{address: 0x004391a2, function_type: PhantomData};
    pub const UPDATE_BUILDING_TILES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> bool> = FunctionDef{address: 0x0043b2f6, function_type: PhantomData};
    pub const DO_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0043ca83, function_type: PhantomData};
    pub const PICK_ZDEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x0043dc11, function_type: PhantomData};
    pub const SET_BUILDING_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0043e6b3, function_type: PhantomData};
    pub const CLEAR_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0043e6ff, function_type: PhantomData};
    pub const GOAL_SET: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32)> = FunctionDef{address: 0x0043e8d3, function_type: PhantomData};
    pub const GET_RANDOM_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0043eb52, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00454488, function_type: PhantomData};
    pub const CLEAR_STATE_VARIABLES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0046ad2c, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00478501, function_type: PhantomData};
    pub const F_ZOO_MESSAGE_TILE_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, u32, i32, i8)> = FunctionDef{address: 0x004807c2, function_type: PhantomData};
    pub const F_ZOO_MESSAGE_TILE_1: FunctionDef<unsafe extern "stdcall" fn(*const u32, u32, i32, u32, u32)> = FunctionDef{address: 0x0048083d, function_type: PhantomData};
    pub const SET_BUILDING_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, IVec3)> = FunctionDef{address: 0x00482c90, function_type: PhantomData};
    pub const NO_SHADOW_PART: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00492e0a, function_type: PhantomData};
    pub const SET_TANK_MODE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x004930dd, function_type: PhantomData};
    pub const CHECK_ELEVATION: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, *const u32, i32) -> bool> = FunctionDef{address: 0x004935aa, function_type: PhantomData};
    pub const IS_ON_PLATFORM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x00496888, function_type: PhantomData};
    pub const NO_UNDER_PART: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004968ce, function_type: PhantomData};
    pub const FORMAT_NAME_MESSAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x0049cfeb, function_type: PhantomData};
    pub const F_ZOO_MESSAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32, u32)> = FunctionDef{address: 0x0049d16d, function_type: PhantomData};
    pub const F_ZOO_MESSAGE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, i8)> = FunctionDef{address: 0x0049d18e, function_type: PhantomData};
    pub const DO_RANDOM_WALK: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i8> = FunctionDef{address: 0x0049dafe, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a30da, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a319c, function_type: PhantomData};
    pub const GET_TARGET_UNIT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004a4b53, function_type: PhantomData};
    pub const IN_FRIENDLY_CHASE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a4bb7, function_type: PhantomData};
    pub const CHASE_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x004a4ca0, function_type: PhantomData};
    pub const GET_FAST_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004a5105, function_type: PhantomData};
    pub const GET_FAST_ANIM_SPEED: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a5194, function_type: PhantomData};
    pub const AVOID_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x004a5508, function_type: PhantomData};
    pub const GET_PATH_TO_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> u32> = FunctionDef{address: 0x004a5b4d, function_type: PhantomData};
    pub const CAUGHT_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x004a60b9, function_type: PhantomData};
    pub const GET_PATH_AWAY_FROM_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004a639e, function_type: PhantomData};
    pub const F_EXIT_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004a7705, function_type: PhantomData};
    pub const CREATE_NAME: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004e1b58, function_type: PhantomData};
    pub const SET_TARGET_GRID_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x004e7289, function_type: PhantomData};
    pub const SET_TARGET_POS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x004e72cc, function_type: PhantomData};
    pub const GET_ICON_ANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x004ee499, function_type: PhantomData};
    pub const INIT_AMBIENT_ANIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8)> = FunctionDef{address: 0x004f53bd, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004f578d, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x004f5c4b, function_type: PhantomData};
    pub const INIT_STATUS_VARS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f5c58, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004f9cf0, function_type: PhantomData};
    pub const SET_IS_REMOVED: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8)> = FunctionDef{address: 0x004fa78e, function_type: PhantomData};
    pub const ABORT_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0050c2ae, function_type: PhantomData};
    pub const IS_TARGET_UNIT_IN_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x0050cf5b, function_type: PhantomData};
    pub const F_WAS_CAUGHT: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0050ed8f, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x005951b3, function_type: PhantomData};
    pub const IS_SHOW_SCRIPT_DONE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0059fa79, function_type: PhantomData};
    pub const FIND_ANY_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const i32, *const i32, i32, i32) -> bool> = FunctionDef{address: 0x005a033a, function_type: PhantomData};
    pub const F_RETURN_TO_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a05e7, function_type: PhantomData};
    pub const HANDLE_SHOW_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u16) -> u32> = FunctionDef{address: 0x005a2415, function_type: PhantomData};
    pub const GET_SHOW_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u16) -> *const c_void> = FunctionDef{address: 0x005a2682, function_type: PhantomData};
    pub const DO_SHOW_ITEM: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u16) -> u32> = FunctionDef{address: 0x005a66c0, function_type: PhantomData};
    pub const END_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005a69a1, function_type: PhantomData};
    pub const DO_BEHAVIOR_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u16) -> u32> = FunctionDef{address: 0x005a6b10, function_type: PhantomData};
    pub const HAS_SHOW_KEEPER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005a6f50, function_type: PhantomData};
    pub const VALIDATE_TRICK_TYPE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u16) -> u32> = FunctionDef{address: 0x005a6f96, function_type: PhantomData};
    pub const GET_SKIP_TRICK_HAPPINESS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a7096, function_type: PhantomData};
    pub const GET_SKIP_TRICK_CHANCE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x005a70f4, function_type: PhantomData};
    pub const VALIDATE_TOY_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u16) -> u32> = FunctionDef{address: 0x005a7168, function_type: PhantomData};
    pub const DO_TOY_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u16) -> u32> = FunctionDef{address: 0x005a7202, function_type: PhantomData};
    pub const F_ENTER_BUILDING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005ad3a6, function_type: PhantomData};
    pub const SET_BUILDING_USE_BS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x005ad535, function_type: PhantomData};
    pub const ABORT_GOAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x005ad7ff, function_type: PhantomData};
    pub const UPDATE_BUILDING_TILES_TAIL: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32, u8, u8, u8, u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x005adc8a, function_type: PhantomData};
    pub const REMOVE_FROM_BUILDING_IF_PRESENT: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005ae65f, function_type: PhantomData};
    pub const RESET_AI: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005ae68b, function_type: PhantomData};
    pub const GET_DEPTH: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x005af19b, function_type: PhantomData};
    pub const INVALIDATE_TARGET: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b24ae, function_type: PhantomData};
    pub const GET_NON_PATH_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0060c9a4, function_type: PhantomData};
    pub const IS_WATER_TRAVELING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0060c9ab, function_type: PhantomData};
    pub const IS_NEED_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const IVec3) -> u8> = FunctionDef{address: 0x0060c9b3, function_type: PhantomData};
    pub const GET_RETURN_BUILDING_STRING: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0060c9bd, function_type: PhantomData};
    pub const DO_FOOD_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u16) -> u32> = FunctionDef{address: 0x00612ed3, function_type: PhantomData};
    pub const FENCES_OK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const bool, *const bool) -> bool> = FunctionDef{address: 0x00612edb, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00612ef7, function_type: PhantomData};
    pub const GET_TERRAIN_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x00612f15, function_type: PhantomData};
    pub const F_ZOO_MESSAGE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, u32, i32, i8)> = FunctionDef{address: 0x00612f22, function_type: PhantomData};
    pub const PICK_DEST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3)> = FunctionDef{address: 0x00613065, function_type: PhantomData};
    pub const GET_HABITAT_FROM_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00613072, function_type: PhantomData};
    pub const GET_HABITAT_FROM_GATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x006130df, function_type: PhantomData};
    pub const DEBUG_CHECK_HABITAT_0X61315B: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x0061315b, function_type: PhantomData};
    pub const SHOW_GOAL_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i32, *const i32, i32, *const u32)> = FunctionDef{address: 0x006131c3, function_type: PhantomData};
    pub const FIND_NEARBY_NEED_SATISFIER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8, *const u32, i32) -> u32> = FunctionDef{address: 0x00613375, function_type: PhantomData};
    pub const GET_SELL_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x0061338b, function_type: PhantomData};
    pub const SET_EXIT_RETURN_BUILDING_BS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x006133a0, function_type: PhantomData};
}

// ZTUnitType class functions
pub mod ztunittype {
    use super::*;

    pub const GET_NAME_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00401fb7, function_type: PhantomData};
    pub const GET_SWIMS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00401fc1, function_type: PhantomData};
    pub const GET_SURFACE: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x00402112, function_type: PhantomData};
    pub const IS_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x004022a4, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00405c15, function_type: PhantomData};
    pub const SET_AVAILABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool)> = FunctionDef{address: 0x0040d3ac, function_type: PhantomData};
    pub const IS_CAST_CLASS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0040f982, function_type: PhantomData};
    pub const GET_ONLY_UNDERWATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x0040f9a2, function_type: PhantomData};
    pub const GET_UNDERWATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u8> = FunctionDef{address: 0x0040fc58, function_type: PhantomData};
    pub const GET_DIRT_TYPE: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x00410438, function_type: PhantomData};
    pub const GET_DINO_DIRT_TYPE: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x0041044c, function_type: PhantomData};
    pub const IS_AMPHIBIOUS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00410e41, function_type: PhantomData};
    pub const GET_PURCHASE_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> f32> = FunctionDef{address: 0x00410f39, function_type: PhantomData};
    pub const GET_MOVE_ANIM_SYMBOL_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00412563, function_type: PhantomData};
    pub const GET_SLOW_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004137da, function_type: PhantomData};
    pub const GET_SOUND_ROOT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x00430a08, function_type: PhantomData};
    pub const GET_TRICK_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0046e647, function_type: PhantomData};
    pub const GET_SURF_SWIM_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00492b83, function_type: PhantomData};
    pub const GET_SUB_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004930f9, function_type: PhantomData};
    pub const GET_SURF_IDLE_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004931a3, function_type: PhantomData};
    pub const GET_SUB_SWIM_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00497323, function_type: PhantomData};
    pub const GET_DIVE_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00497388, function_type: PhantomData};
    pub const GET_RISE_ANIM_SYMBOL: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004973b5, function_type: PhantomData};
    pub const SET_IDLE_ANIMATION: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b54ea, function_type: PhantomData};
    pub const SET_IDLE_ANIMATION_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004b5504, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, u32) -> bool> = FunctionDef{address: 0x004b5681, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004b5c71, function_type: PhantomData};
    pub const GET_IDLE_ANIM_SYMBOL_WATER: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b6365, function_type: PhantomData};
    pub const GET_TRICK: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004b933a, function_type: PhantomData};
    pub const LOAD_DATA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004bb628, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> = FunctionDef{address: 0x004be558, function_type: PhantomData};
    pub const LOAD_GLOBAL_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x004bf2ba, function_type: PhantomData};
    pub const GET_HELP_ID: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x004e1485, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x00500a69, function_type: PhantomData};
    pub const GET_FAST_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0050cda0, function_type: PhantomData};
    pub const GET_TRASH_TYPE: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x0052cfbe, function_type: PhantomData};
    pub const LOAD_CHARACTERISTICS_TAIL_0X598A85: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32, u32, u32, u32, u16, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u8, u32, u32, u32, u8, u8, u32) -> u32> = FunctionDef{address: 0x00598a85, function_type: PhantomData};
    pub const SET_TRICK_AVAILABLE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, bool)> = FunctionDef{address: 0x0059b599, function_type: PhantomData};
    pub const GET_SHOW_ITEM: FunctionDef<unsafe extern "stdcall" fn(u16, u32) -> u32> = FunctionDef{address: 0x005a263a, function_type: PhantomData};
    pub const LOAD_ANIMATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0061517e, function_type: PhantomData};
    pub const LOAD_BSFUNCTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> bool> = FunctionDef{address: 0x00615183, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x00615195, function_type: PhantomData};
    pub const CREATE_ENTITY: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006151b3, function_type: PhantomData};
    pub const LOAD_ICONS_NOARGS: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x006151d5, function_type: PhantomData};
    pub const GET_MEDIUM_ANIM_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x006151da, function_type: PhantomData};
}

// ZTViewingArea class functions
pub mod ztviewingarea {
    use super::*;

    pub const UPDATE_AMBIENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004358f2, function_type: PhantomData};
    pub const HAS_OA: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> bool> = FunctionDef{address: 0x0043aac6, function_type: PhantomData};
    pub const RECALCULATE_CHARACTERISTICS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00447957, function_type: PhantomData};
    pub const RECALCULATE_OA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004479fd, function_type: PhantomData};
    pub const ADD_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0044ebe6, function_type: PhantomData};
    pub const GET_EWEXTENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x0044ee46, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void) -> *const u32> = FunctionDef{address: 0x0044ee8e, function_type: PhantomData};
    pub const GET_NSEXTENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x0044f0f2, function_type: PhantomData};
    pub const CLEAR_TILE_OF_VA: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004590c7, function_type: PhantomData};
    pub const DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00459196, function_type: PhantomData};
    pub const CREATE_OA: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f380b, function_type: PhantomData};
    pub const REMOVE_TILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0050bc1a, function_type: PhantomData};
}

// ZTVisibilityTesting class functions
pub mod ztvisibilitytesting {
    use super::*;

    pub const TEST_LOS: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x004f2d44, function_type: PhantomData};
}

// ZTWorldMgr class functions
pub mod ztworldmgr {
    use super::*;

    pub const SATISFIES: FunctionDef<unsafe extern "cdecl" fn(i32, *const i8, *const u32) -> u32> = FunctionDef{address: 0x0041239d, function_type: PhantomData};
    pub const GET_BUILDING_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00413db8, function_type: PhantomData};
    pub const REMOVE_WATER_EFFECT: FunctionDef<unsafe extern "stdcall" fn(*const i32)> = FunctionDef{address: 0x0041e2b0, function_type: PhantomData};
    pub const PLACE_WATER_EFFECT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> bool> = FunctionDef{address: 0x00424708, function_type: PhantomData};
    pub const GET_WATER_EFFECT: FunctionDef<unsafe extern "fastcall" fn(i32) -> *const u32> = FunctionDef{address: 0x004247f9, function_type: PhantomData};
    pub const NEW_WATER_EFFECT: FunctionDef<unsafe extern "fastcall" fn(i32) -> u32> = FunctionDef{address: 0x00424825, function_type: PhantomData};
    pub const FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const IVec3) -> u32> = FunctionDef{address: 0x00425e30, function_type: PhantomData};
    pub const GET_ATTRACTIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00427f43, function_type: PhantomData};
    pub const GET_GAWK_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00427fd9, function_type: PhantomData};
    pub const GET_NUM_SITES: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x004281fd, function_type: PhantomData};
    pub const GET_NEED_FROM_INDEX: FunctionDef<unsafe extern "cdecl" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0042aeaf, function_type: PhantomData};
    pub const CHECK_ADJACENT_ELECTRIC_FENCE_TO_TILE_IN_DIRECTION: FunctionDef<unsafe extern "stdcall" fn(*const i32, u32) -> bool> = FunctionDef{address: 0x0042ec8b, function_type: PhantomData};
    pub const CHECK_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE_IN_DIRECTION: FunctionDef<unsafe extern "stdcall" fn(*const i32, u32) -> bool> = FunctionDef{address: 0x0042ee42, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00435921, function_type: PhantomData};
    pub const UPDATE_AMBIENT_ENTITIES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00435adf, function_type: PhantomData};
    pub const LISTEN: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00435b24, function_type: PhantomData};
    pub const GET_EVENTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x00435b7a, function_type: PhantomData};
    pub const GET_NEED_INDEX: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> i8> = FunctionDef{address: 0x0043aa46, function_type: PhantomData};
    pub const FIND_NEAREST_UNSEEN_STARTING_SHOW: FunctionDef<unsafe extern "stdcall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00440f0c, function_type: PhantomData};
    pub const GET_STAFF_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> i32> = FunctionDef{address: 0x0044642f, function_type: PhantomData};
    pub const ADD_TO_ALL_BUILDING_LISTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x00451650, function_type: PhantomData};
    pub const ADD_TO_BUILDING_LIST: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, u32) -> u32> = FunctionDef{address: 0x004516a9, function_type: PhantomData};
    pub const ADD_TO_GAWK_SCENERY_LIST: FunctionDef<unsafe extern "stdcall" fn(i32) -> bool> = FunctionDef{address: 0x00451785, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32) -> bool> = FunctionDef{address: 0x00452e13, function_type: PhantomData};
    pub const INIT_AFTER_LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> bool> = FunctionDef{address: 0x004534e6, function_type: PhantomData};
    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004611d4, function_type: PhantomData};
    pub const CREATE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0046498e, function_type: PhantomData};
    pub const REMOVE_FROM_MEMBER_LISTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0046b5bf, function_type: PhantomData};
    pub const SET_GRANDSTAND_PRICE: FunctionDef<unsafe extern "stdcall" fn(i16, f32)> = FunctionDef{address: 0x004742ed, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0047704c, function_type: PhantomData};
    pub const REMOVE_ALL_TANK_OWNED_TRANSIENTS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00479eba, function_type: PhantomData};
    pub const REMOVE_TRANSIENTS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00479efa, function_type: PhantomData};
    pub const REMOVE_ALL_WATER_EFFECTS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x00479f0b, function_type: PhantomData};
    pub const RESTORE_ALL_TANK_OWNED_TRANSIENTS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0047a162, function_type: PhantomData};
    pub const GET_OBJECT_LIST_OBJECTS: FunctionDef<unsafe extern "stdcall" fn(*const u8) -> u32> = FunctionDef{address: 0x004a25b5, function_type: PhantomData};
    pub const FIND_ADJACENT_ELECTRIC_FENCE_TO_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32) -> u32> = FunctionDef{address: 0x004a3383, function_type: PhantomData};
    pub const LOAD_TYPES: FunctionDef<unsafe extern "thiscall" fn(*const u32, bool) -> bool> = FunctionDef{address: 0x004bf19a, function_type: PhantomData};
    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c6a77, function_type: PhantomData};
    pub const INIT_BUILDING_MAP: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004c75ae, function_type: PhantomData};
    pub const GUESTICIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004c9d8c, function_type: PhantomData};
    pub const RESET_GUESTS_WITHOUT_REMOVING: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004c9eae, function_type: PhantomData};
    pub const RESET_SCENERY: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x004c9f8a, function_type: PhantomData};
    pub const RESET_ANIMAL_COUNTS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c9fd4, function_type: PhantomData};
    pub const HEAL_ALL_FENCES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ca4fa, function_type: PhantomData};
    pub const PLAY_SMILE_SOUND_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d954a, function_type: PhantomData};
    pub const PLAY_FROWN_SOUND_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004d9573, function_type: PhantomData};
    pub const PLAY_SMILE_SOUND_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004dbf90, function_type: PhantomData};
    pub const ADD_TO_OBJECT_LIST: FunctionDef<unsafe extern "stdcall" fn(*const u8, u32)> = FunctionDef{address: 0x004fdf04, function_type: PhantomData};
    pub const CREATE_SCENERY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32, *const u32, IVec3) -> *const u32> = FunctionDef{address: 0x004fe07c, function_type: PhantomData};
    pub const REMOVE_FROM_OBJECT_LIST: FunctionDef<unsafe extern "stdcall" fn(*const u8, i32)> = FunctionDef{address: 0x004fe8f7, function_type: PhantomData};
    pub const REMOVE_FROM_ALL_BUILDING_LISTS: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> u32> = FunctionDef{address: 0x005002ac, function_type: PhantomData};
    pub const REMOVE_FROM_BUILDING_LIST: FunctionDef<unsafe extern "stdcall" fn(*const u8, *const i32) -> u32> = FunctionDef{address: 0x00500339, function_type: PhantomData};
    pub const REMOVE_FROM_GAWK_SCENERY_LIST: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> u32> = FunctionDef{address: 0x0050059c, function_type: PhantomData};
    pub const DESTRUCTOR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0057cce9, function_type: PhantomData};
    pub const DESTRUCTOR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> = FunctionDef{address: 0x0057cefb, function_type: PhantomData};
    pub const ADD_AMBIENT_EFFECT: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x0059148e, function_type: PhantomData};
    pub const PRUNE_GAWK_SCENERY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005941f2, function_type: PhantomData};
    pub const GET_GRANDSTANDS_UPKEEP: FunctionDef<unsafe extern "thiscall" fn(*const u32, i16) -> f32> = FunctionDef{address: 0x0059e8f0, function_type: PhantomData};
    pub const PLAY_SHOW_SOUND: FunctionDef<unsafe extern "stdcall" fn(u32, u16, *const i32)> = FunctionDef{address: 0x005a28fb, function_type: PhantomData};
    pub const SEND_EVENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, u16, u32, u8, u32, u16, u16)> = FunctionDef{address: 0x005a8706, function_type: PhantomData};
    pub const PLAY_FROWN_SOUND_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005acf8a, function_type: PhantomData};
    pub const UPDATE_SHOW_ASSOCIATIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b3068, function_type: PhantomData};
    pub const TRANS_TO_VER2: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0060d478, function_type: PhantomData};
    pub const TRANS_TO_VER20: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0060d58f, function_type: PhantomData};
    pub const RUBBLE_ALL_BUILDINGS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0060d694, function_type: PhantomData};
    pub const RUBBLE_ALL_CARS: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0060d8e3, function_type: PhantomData};
    pub const BOX_UP_AND_FIND_APLACE_FOR_ANIMAL: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const u32) -> u32> = FunctionDef{address: 0x0060da6b, function_type: PhantomData};
    pub const FIND_APLACE_FOR_STAFF_MEMBER: FunctionDef<unsafe extern "stdcall" fn(*const u32, *const c_void) -> u32> = FunctionDef{address: 0x0060dd71, function_type: PhantomData};
}

// ZooStatus class functions
pub mod zoostatus {
    use super::*;

    pub const GET_CHILD_ADMISSION_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const f32) -> *const f32> = FunctionDef{address: 0x00412c63, function_type: PhantomData};
    pub const GET_STATUS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32, i32) -> f32> = FunctionDef{address: 0x0041dd64, function_type: PhantomData};
    pub const SPEND_MARKETING: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0041f368, function_type: PhantomData};
    pub const SPEND_RESEARCH: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0041f3f3, function_type: PhantomData};
    pub const CALCULATE_SUMS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041f881, function_type: PhantomData};
    pub const RATING_CHECKS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041fcc1, function_type: PhantomData};
    pub const MESSAGE_CHECKS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00420347, function_type: PhantomData};
    pub const NEWGUEST_CHECKS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00424375, function_type: PhantomData};
    pub const F_CHANCE: FunctionDef<unsafe extern "stdcall" fn(i32) -> bool> = FunctionDef{address: 0x004244ab, function_type: PhantomData};
    pub const ADMISSION_MESSAGE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32)> = FunctionDef{address: 0x00429d68, function_type: PhantomData};
    pub const BUY_PEOPLE_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0042df22, function_type: PhantomData};
    pub const INCREASE_DONATIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0042ebbe, function_type: PhantomData};
    pub const UPDATE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004351a9, function_type: PhantomData};
    pub const HEAL_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0047039e, function_type: PhantomData};
    pub const SAVE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> bool> = FunctionDef{address: 0x0047ad4e, function_type: PhantomData};
    pub const SPEND_MAINT_WAGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x00483d34, function_type: PhantomData};
    pub const FINANCE_CHECKS: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00483f11, function_type: PhantomData};
    pub const INCREASE_ENDOWMENT: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0048442b, function_type: PhantomData};
    pub const SPEND_GUIDE_WAGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0048bd8b, function_type: PhantomData};
    pub const REFUND_ANIMAL_COST: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0048d2da, function_type: PhantomData};
    pub const PURCHASE_FOOD: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0048f7e9, function_type: PhantomData};
    pub const SPEND_BUILDING_UPKEEP: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x0049bd80, function_type: PhantomData};
    pub const F_ZOO_MESSAGE: FunctionDef<unsafe extern "stdcall" fn(*const u32, u32, u32, i32)> = FunctionDef{address: 0x0049ce6b, function_type: PhantomData};
    pub const OVERRIDE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004bbef5, function_type: PhantomData};
    pub const SET_ADULT_ADMISSION_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x004bbf10, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x004c2683, function_type: PhantomData};
    pub const RESET_FINANCE_INFO: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004c9f13, function_type: PhantomData};
    pub const SPEND_CONSTRUCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x004d9250, function_type: PhantomData};
    pub const BUY_ANIMAL: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x004e1fde, function_type: PhantomData};
    pub const GET_ADULT_ADMISSION_PRICE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const f32) -> *const f32> = FunctionDef{address: 0x004f6db4, function_type: PhantomData};
    pub const F_CREATE_GUEST: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f6e3c, function_type: PhantomData};
    pub const INCREASE_ADMISSIONS_INCOME: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x004f7da4, function_type: PhantomData};
    pub const INCREASE_ADMISSIONS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x004f7e2f, function_type: PhantomData};
    pub const REFUND_CONSTRUCTION: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x004f9329, function_type: PhantomData};
    pub const ANIMAL_ESCAPED: FunctionDef<unsafe extern "fastcall" fn(i32)> = FunctionDef{address: 0x0050cde4, function_type: PhantomData};
    pub const SHOW_PRICES: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00530329, function_type: PhantomData};
    pub const LOAD: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> bool> = FunctionDef{address: 0x0059497f, function_type: PhantomData};
    pub const INCREASE_SHOW_ADMISSION: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x005a9718, function_type: PhantomData};
    pub const SPEND_KEEPER_WAGES: FunctionDef<unsafe extern "thiscall" fn(*const u32, f32)> = FunctionDef{address: 0x005ad038, function_type: PhantomData};
    pub const CHANGE_ENDOWMENT_MEMBERS: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32)> = FunctionDef{address: 0x005ad160, function_type: PhantomData};
    pub const F_GRANT_DONATION: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00613e4a, function_type: PhantomData};
}

// bfinternat class functions
pub mod bfinternat {
    use super::*;

    pub const GET_MONEY_TEXT_0: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, i8) -> *const u32> = FunctionDef{address: 0x0040eca1, function_type: PhantomData};
    pub const SET_MONEY_TEXT_0: FunctionDef<unsafe extern "cdecl" fn(i32, f32, i8)> = FunctionDef{address: 0x0040ed88, function_type: PhantomData};
    pub const GET_NUMBER_TEXT: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, i8) -> *const u32> = FunctionDef{address: 0x00417879, function_type: PhantomData};
    pub const GET_DATE_TEXT: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, u32, i32) -> *const u32> = FunctionDef{address: 0x0041d39c, function_type: PhantomData};
    pub const SET_DATE_TEXT: FunctionDef<unsafe extern "cdecl" fn(i32, u32, u32, i32)> = FunctionDef{address: 0x0041d4df, function_type: PhantomData};
    pub const GET_MONEY_TEXT_1: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, i8) -> *const u32> = FunctionDef{address: 0x004ef4d4, function_type: PhantomData};
    pub const SET_MONEY_TEXT_1: FunctionDef<unsafe extern "cdecl" fn(i32, u32, i8)> = FunctionDef{address: 0x004ef5eb, function_type: PhantomData};
    pub const SET_NUMBER_TEXT: FunctionDef<unsafe extern "cdecl" fn(i32, u32, i8)> = FunctionDef{address: 0x004efe4f, function_type: PhantomData};
    pub const GET_TEXT_RESOURCE: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004f00f6, function_type: PhantomData};
    pub const SET_TEXT_RESOURCE: FunctionDef<unsafe extern "cdecl" fn(i32, u32)> = FunctionDef{address: 0x004f0264, function_type: PhantomData};
    pub const GET_MONTH_ABBREVIATION: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x0052f74b, function_type: PhantomData};
    pub const INIT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005358b7, function_type: PhantomData};
    pub const GET_CURRENCY_SYMBOL: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x005fe02d, function_type: PhantomData};
}

// cls_0x52cc94 class functions
pub mod cls_0x52cc94 {
    use super::*;

    pub const ZETA_PSI: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00607434, function_type: PhantomData};
}

// mapInfo_t class functions
pub mod mapinfo_t {
    use super::*;

    pub const CONSTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x00513273, function_type: PhantomData};
}

// msvc_crt class functions
pub mod msvc_crt {
    use super::*;

    pub const MEMMOVE_TAIL_0X401277: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00401277, function_type: PhantomData};
    pub const FREE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004025d7, function_type: PhantomData};
    pub const FILBUF: FunctionDef<unsafe extern "cdecl" fn(*const u8) -> u32> = FunctionDef{address: 0x00402d32, function_type: PhantomData};
    pub const TOLOWER: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0040343c, function_type: PhantomData};
    pub const MEMCPY: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x00403d90, function_type: PhantomData};
    pub const MEMCPY_TAIL_0X403DE4: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00403de4, function_type: PhantomData};
    pub const FREAD: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, u32, *const u8) -> u32> = FunctionDef{address: 0x00403e06, function_type: PhantomData};
    pub const READ_LK: FunctionDef<unsafe extern "cdecl" fn(u32, *const i8, *const i8) -> i32> = FunctionDef{address: 0x00403ed4, function_type: PhantomData};
    pub const FLUSH: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> u32> = FunctionDef{address: 0x00403ffe, function_type: PhantomData};
    pub const ALLDIV: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32) -> u64> = FunctionDef{address: 0x0040574a, function_type: PhantomData};
    pub const STRLEN: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> *const i8> = FunctionDef{address: 0x00405975, function_type: PhantomData};
    pub const OUTPUT_TAIL_0X4060BA: FunctionDef<unsafe extern "fastcall" fn(u32, u32) -> u32> = FunctionDef{address: 0x004060ba, function_type: PhantomData};
    pub const WRITE_STRING: FunctionDef<unsafe extern "cdecl" fn(*const u8, i32, *const u8, *const i32)> = FunctionDef{address: 0x0040612a, function_type: PhantomData};
    pub const OUTPUT_TAIL_0X40618A: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0040618a, function_type: PhantomData};
    pub const WRITE_MULTI_CHAR: FunctionDef<unsafe extern "cdecl" fn(u32, i32, *const i8, *const i32)> = FunctionDef{address: 0x0040620d, function_type: PhantomData};
    pub const WRITE_CHAR: FunctionDef<unsafe extern "cdecl" fn(u32, *const i8, *const i32)> = FunctionDef{address: 0x00406221, function_type: PhantomData};
    pub const GET_INT_ARG: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> u32> = FunctionDef{address: 0x00406670, function_type: PhantomData};
    pub const OUTPUT_TAIL_0X4066C4: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004066c4, function_type: PhantomData};
    pub const OUTPUT_TAIL_0X4066CC: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004066cc, function_type: PhantomData};
    pub const OUTPUT_TAIL_0X40677D: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0040677d, function_type: PhantomData};
    pub const MSIZE: FunctionDef<unsafe extern "cdecl" fn(u32) -> u32> = FunctionDef{address: 0x0040d212, function_type: PhantomData};
    pub const ONEXIT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0040d262, function_type: PhantomData};
    pub const ATEXIT: FunctionDef<unsafe extern "cdecl" fn(i32) -> i32> = FunctionDef{address: 0x0040d299, function_type: PhantomData};
    pub const REALLOC: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const u32) -> *const i32> = FunctionDef{address: 0x0040d2ab, function_type: PhantomData};
    pub const STRCHR: FunctionDef<unsafe extern "cdecl" fn(*const u32, i8) -> *const u32> = FunctionDef{address: 0x0040e879, function_type: PhantomData};
    pub const XTOA: FunctionDef<unsafe extern "cdecl" fn(u32, *const i8, u32, i32)> = FunctionDef{address: 0x0040eefb, function_type: PhantomData};
    pub const CEIL: FunctionDef<unsafe extern "cdecl" fn(*const f32, f64) -> *const f32> = FunctionDef{address: 0x00415f2e, function_type: PhantomData};
    pub const FREE_OSFHND: FunctionDef<unsafe extern "cdecl" fn(u32) -> u32> = FunctionDef{address: 0x004531ef, function_type: PhantomData};
    pub const CLOSE_LK: FunctionDef<unsafe extern "stdcall" fn(u32) -> u32> = FunctionDef{address: 0x00453244, function_type: PhantomData};
    pub const FLSBUF: FunctionDef<unsafe extern "stdcall" fn(u32, *const i8) -> u32> = FunctionDef{address: 0x0047764e, function_type: PhantomData};
    pub const FLSBUF_TAIL_0X47980E: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0047980e, function_type: PhantomData};
    pub const STRCMP_TAIL_0X479E89: FunctionDef<unsafe extern "fastcall" fn(*const u8, *const u32) -> i32> = FunctionDef{address: 0x00479e89, function_type: PhantomData};
    pub const SBH_ALLOC_NEW_REGION_TAIL_0X48FDBB: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0048fdbb, function_type: PhantomData};
    pub const SBH_ALLOC_NEW_REGION: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x004ab8c9, function_type: PhantomData};
    pub const I10_OUTPUT: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32, i32, u8, *const i16) -> u32> = FunctionDef{address: 0x004b1251, function_type: PhantomData};
    pub const OUTPUT_TAIL_0X4B14E7: FunctionDef<unsafe extern "fastcall" fn(i32, i32)> = FunctionDef{address: 0x004b14e7, function_type: PhantomData};
    pub const SOPEN: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32, u32) -> u32> = FunctionDef{address: 0x004c6245, function_type: PhantomData};
    pub const FSOPEN: FunctionDef<unsafe extern "cdecl" fn(u32, *const i8, u32)> = FunctionDef{address: 0x004c63f8, function_type: PhantomData};
    pub const OPENFILE: FunctionDef<unsafe extern "cdecl" fn(u32, *const i8, u32, *const u32) -> *const u32> = FunctionDef{address: 0x004c642e, function_type: PhantomData};
    pub const ALLOC_OSFHND: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x004c6498, function_type: PhantomData};
    pub const GETSTREAM_TAIL_0X4C64EC: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c64ec, function_type: PhantomData};
    pub const GETSTREAM: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004c6504, function_type: PhantomData};
    pub const SET_OSFHND: FunctionDef<unsafe extern "cdecl" fn(u32, u32) -> u32> = FunctionDef{address: 0x004c6578, function_type: PhantomData};
    pub const MEMSET: FunctionDef<unsafe extern "cdecl" fn(*const u32, u8, u32) -> *const u32> = FunctionDef{address: 0x004f299f, function_type: PhantomData};
    pub const STRNCPY_TAIL_0X511BF6: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x00511bf6, function_type: PhantomData};
    pub const STRNCPY_TAIL_0X511C16: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8, u8, u8, u32) -> u32> = FunctionDef{address: 0x00511c16, function_type: PhantomData};
    pub const STRNCPY_TAIL_0X511C26: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x00511c26, function_type: PhantomData};
    pub const STRCMP: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u8) -> i32> = FunctionDef{address: 0x00533817, function_type: PhantomData};
    pub const STRCPY: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00533948, function_type: PhantomData};
    pub const STRCAT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00533952, function_type: PhantomData};
    pub const TOUPPER: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> u32> = FunctionDef{address: 0x0053453a, function_type: PhantomData};
    pub const STRTOXL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u8, *const u8, u32) -> *const u8> = FunctionDef{address: 0x005345e4, function_type: PhantomData};
    pub const STRTOUL: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u8, *const u8)> = FunctionDef{address: 0x0053472d, function_type: PhantomData};
    pub const STRTOK: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8) -> u32> = FunctionDef{address: 0x0053491b, function_type: PhantomData};
    pub const SETLOCALE: FunctionDef<unsafe extern "stdcall" fn(i32, *const u32) -> *const u32> = FunctionDef{address: 0x00534fee, function_type: PhantomData};
    pub const PROCESS_CODE_PAGE: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x005351b5, function_type: PhantomData};
    pub const CVTDATE: FunctionDef<unsafe extern "cdecl" fn(i32, i32, u32, i32, i32, i32, i32, i32, i32, i32, i32)> = FunctionDef{address: 0x005383fa, function_type: PhantomData};
    pub const GETENV: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> *const i8> = FunctionDef{address: 0x005385c9, function_type: PhantomData};
    pub const DOEXIT: FunctionDef<unsafe extern "cdecl" fn(u32, i32, i32)> = FunctionDef{address: 0x0057e3f7, function_type: PhantomData};
    pub const STRNCPY_TAIL_0X5B3D04: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32> = FunctionDef{address: 0x005b3d04, function_type: PhantomData};
    pub const REALLOC_TAIL_0X5FB0F3: FunctionDef<unsafe extern "stdcall" fn() -> *const i32> = FunctionDef{address: 0x005fb0f3, function_type: PhantomData};
    pub const CRT_MESSAGE_BOX_A: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32) -> i32> = FunctionDef{address: 0x005fd2bd, function_type: PhantomData};
    pub const CALLNEWH: FunctionDef<unsafe extern "cdecl" fn(u32) -> u32> = FunctionDef{address: 0x005fd346, function_type: PhantomData};
    pub const ABORT: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x00629b1c, function_type: PhantomData};
    pub const WCTOMB: FunctionDef<unsafe extern "cdecl" fn(u32, i8) -> u32> = FunctionDef{address: 0x00629dea, function_type: PhantomData};
    pub const GET_SHORT_ARG: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> u32> = FunctionDef{address: 0x0062a138, function_type: PhantomData};
    pub const GET_INT64_ARG: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> u64> = FunctionDef{address: 0x0062a54e, function_type: PhantomData};
    pub const FINDENV: FunctionDef<unsafe extern "cdecl" fn(*const u8, i32) -> i32> = FunctionDef{address: 0x0062c66d, function_type: PhantomData};
    pub const COPY_ENVIRON: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> *const u32> = FunctionDef{address: 0x0062c6c5, function_type: PhantomData};
}

// msvc_std class functions
pub mod msvc_std {
    use super::*;

    pub const STORE4: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x004010b6, function_type: PhantomData};
    pub const IDENTITY_0X4010DA: FunctionDef<unsafe extern "stdcall" fn(*const c_void) -> *const c_void> = FunctionDef{address: 0x004010da, function_type: PhantomData};
    pub const COPY_GXMIXER_LINK_0X4016D4: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const c_void) -> *const c_void> = FunctionDef{address: 0x004016d4, function_type: PhantomData};
    pub const LIST_DISTANCE: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, *const i32)> = FunctionDef{address: 0x004017b8, function_type: PhantomData};
    pub const DISTANCE_TREE_ITER_0X4018F7: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const i32)> = FunctionDef{address: 0x004018f7, function_type: PhantomData};
    pub const IDENTITY_0X40283A: FunctionDef<unsafe extern "cdecl" fn(*const c_void) -> *const c_void> = FunctionDef{address: 0x0040283a, function_type: PhantomData};
    pub const COPY_CTOR_8BYTE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x00403150, function_type: PhantomData};
    pub const UNINITIALIZED_COPY12_0X403639: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00403639, function_type: PhantomData};
    pub const COPY_BYTES_0X4049E2: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8, *const u8) -> *const u8> = FunctionDef{address: 0x004049e2, function_type: PhantomData};
    pub const COPY_UINT_0X404A04: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00404a04, function_type: PhantomData};
    pub const COPY4_UNCHECKED: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const u32) -> *const u32> = FunctionDef{address: 0x00404a81, function_type: PhantomData};
    pub const COPY_UCHAR_0X404C2D: FunctionDef<unsafe extern "cdecl" fn(*const u8, i32, *const u8) -> *const u8> = FunctionDef{address: 0x00404c2d, function_type: PhantomData};
    pub const TYPE_TRAITS_TAG_0X404FA5: FunctionDef<unsafe extern "cdecl" fn(*const u8)> = FunctionDef{address: 0x00404fa5, function_type: PhantomData};
    pub const STRING_EQ_0X40DA1D: FunctionDef<unsafe extern "cdecl" fn(*const i8, *const i8) -> u32> = FunctionDef{address: 0x0040da1d, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_GXMIXER_LINK: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0040e1a6, function_type: PhantomData};
    pub const RAND: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x0040f103, function_type: PhantomData};
    pub const COPY_GXMIXER_LINK_0X410BB7: FunctionDef<unsafe extern "cdecl" fn(*const i32, i32, *const c_void) -> *const c_void> = FunctionDef{address: 0x00410bb7, function_type: PhantomData};
    pub const COPY4: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x00410dca, function_type: PhantomData};
    pub const FINAL_INSERTION_SORT_0X4112DF: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const c_void)> = FunctionDef{address: 0x004112df, function_type: PhantomData};
    pub const ASSIGN_NUL_0X413325: FunctionDef<unsafe extern "stdcall" fn(*const i8, i32)> = FunctionDef{address: 0x00413325, function_type: PhantomData};
    pub const PUSH_HEAP_0X415518: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, u32, *const u8)> = FunctionDef{address: 0x00415518, function_type: PhantomData};
    pub const FIND_LIST4: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x0041796a, function_type: PhantomData};
    pub const DISTANCE_TREE_ITER_THUNK_0X42790D: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const i32)> = FunctionDef{address: 0x0042790d, function_type: PhantomData};
    pub const LINEAR_INSERT_0X429B8C: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32, *const u8)> = FunctionDef{address: 0x00429b8c, function_type: PhantomData};
    pub const MINFLOAT: FunctionDef<unsafe extern "cdecl" fn(*const f32, *const f32) -> *const f32> = FunctionDef{address: 0x00446c2e, function_type: PhantomData};
    pub const LESSINT: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32) -> bool> = FunctionDef{address: 0x00448735, function_type: PhantomData};
    pub const SORT_LOOP_0X44B49E: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, u32, i32) -> i32> = FunctionDef{address: 0x0044b49e, function_type: PhantomData};
    pub const UNGUARDED_INSERT_0X44B729: FunctionDef<unsafe extern "cdecl" fn(*const i32, i32, i32)> = FunctionDef{address: 0x0044b729, function_type: PhantomData};
    pub const COPY_ZTBUILDING_SLOT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00451370, function_type: PhantomData};
    pub const FINAL_INSERTION_SORT_0X4629AF: FunctionDef<unsafe extern "cdecl" fn(i32, i32)> = FunctionDef{address: 0x004629af, function_type: PhantomData};
    pub const UNGUARDED_INSERT_0X462B01: FunctionDef<unsafe extern "cdecl" fn(i32, u32, i32, u32, u32, u32)> = FunctionDef{address: 0x00462b01, function_type: PhantomData};
    pub const LINEAR_INSERT_0X462C0C: FunctionDef<unsafe extern "cdecl" fn(i32, i32, u32, i32, u32, u32, u32)> = FunctionDef{address: 0x00462c0c, function_type: PhantomData};
    pub const SORT_LOOP_0X463121: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32, i32) -> i32> = FunctionDef{address: 0x00463121, function_type: PhantomData};
    pub const SORT_LOOP_TAIL_0X46328F: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0046328f, function_type: PhantomData};
    pub const UNGUARDED_PARTITION_0X4632C5: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32, i32) -> *const u32> = FunctionDef{address: 0x004632c5, function_type: PhantomData};
    pub const COPY_ZTMEGATILE: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x0047cdfe, function_type: PhantomData};
    pub const DESTROY_RANGE_ZTMEGATILE: FunctionDef<unsafe extern "cdecl" fn(i32, i32)> = FunctionDef{address: 0x0047ce5b, function_type: PhantomData};
    pub const ADJUST_HEAP_0X47FC4C: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32, i32)> = FunctionDef{address: 0x0047fc4c, function_type: PhantomData};
    pub const MAKE_HEAP_0X47FD24: FunctionDef<unsafe extern "cdecl" fn(*const i32, i32)> = FunctionDef{address: 0x0047fd24, function_type: PhantomData};
    pub const MAXFLOAT: FunctionDef<unsafe extern "cdecl" fn(*const f32, *const f32) -> *const f32> = FunctionDef{address: 0x00493d80, function_type: PhantomData};
    pub const SORT_LOOP_0X49D9C2: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const c_void, i32, *const c_void)> = FunctionDef{address: 0x0049d9c2, function_type: PhantomData};
    pub const COPY_BACKWARD_BFPOS_0X49FA67: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const u32) -> *const u32> = FunctionDef{address: 0x0049fa67, function_type: PhantomData};
    pub const COPY_GXCANVAS_0X4B1FDB: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const c_void) -> *const c_void> = FunctionDef{address: 0x004b1fdb, function_type: PhantomData};
    pub const FIND_STRING_0X4E8C85: FunctionDef<unsafe extern "cdecl" fn(*const i8, *const i8, *const i8) -> *const i8> = FunctionDef{address: 0x004e8c85, function_type: PhantomData};
    pub const COPY12_0X4F6AB2: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u32) -> *const u32> = FunctionDef{address: 0x004f6ab2, function_type: PhantomData};
    pub const TREE_BUYNODE_COPY: FunctionDef<unsafe extern "stdcall" fn(*const u8)> = FunctionDef{address: 0x004f9283, function_type: PhantomData};
    pub const UNINITIALIZED_COPYBASIC_STRING_0X4FCED4: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004fced4, function_type: PhantomData};
    pub const COPY_BFTERRAIN_TYPE_INFO_0X504706: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32) -> i32> = FunctionDef{address: 0x00504706, function_type: PhantomData};
    pub const COPY_BFPATH_TYPE_INFO_0X504834: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32) -> i32> = FunctionDef{address: 0x00504834, function_type: PhantomData};
    pub const FIND_PAIR_0X50ABCC: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x0050abcc, function_type: PhantomData};
    pub const SEARCH_0X511C33: FunctionDef<unsafe extern "cdecl" fn(*const i8, *const i8, *const i8, *const i8) -> *const i8> = FunctionDef{address: 0x00511c33, function_type: PhantomData};
    pub const SEARCH_TAIL_0X5120DC: FunctionDef<unsafe extern "fastcall" fn(*const i8, *const i8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005120dc, function_type: PhantomData};
    pub const IDENTITY_0X52A3A9: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x0052a3a9, function_type: PhantomData};
    pub const SORT_LOOP_0X52A3B5: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32, i32) -> *const i16> = FunctionDef{address: 0x0052a3b5, function_type: PhantomData};
    pub const FINAL_INSERTION_SORT_0X52A3E3: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8)> = FunctionDef{address: 0x0052a3e3, function_type: PhantomData};
    pub const SWAPBASIC_STRING_0X52A420: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x0052a420, function_type: PhantomData};
    pub const UNGUARDED_INSERT_0X52A515: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u32, *const u32, i32)> = FunctionDef{address: 0x0052a515, function_type: PhantomData};
    pub const LINEAR_INSERT_0X52A5BF: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8, *const u32, *const u32, i32)> = FunctionDef{address: 0x0052a5bf, function_type: PhantomData};
    pub const UNGUARDED_PARTITION_0X52A7AA: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32, i32, i32) -> *const u32> = FunctionDef{address: 0x0052a7aa, function_type: PhantomData};
    pub const MEDIAN_0X52A96C: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8, *const u8) -> *const u8> = FunctionDef{address: 0x0052a96c, function_type: PhantomData};
    pub const DEALLOCATE_ZTHABITAT_CELL: FunctionDef<unsafe extern "stdcall" fn(*const c_void, u32)> = FunctionDef{address: 0x0057e4c8, function_type: PhantomData};
    pub const UNINITIALIZED_FILL_NVECTORINT_0X58F31F: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const i32) -> *const u32> = FunctionDef{address: 0x0058f31f, function_type: PhantomData};
    pub const COPY12_0X59116C: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const u32) -> *const u32> = FunctionDef{address: 0x0059116c, function_type: PhantomData};
    pub const UNINITIALIZED_COPY16_0X592CD9: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x00592cd9, function_type: PhantomData};
    pub const COPY_BACKWARDVECTORINT_0X5FE7AB: FunctionDef<unsafe extern "cdecl" fn(i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x005fe7ab, function_type: PhantomData};
    pub const UNINITIALIZED_COPYVECTORINT_0X5FE8F2: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, *const u32) -> *const u32> = FunctionDef{address: 0x005fe8f2, function_type: PhantomData};
    pub const POP_HEAP_0X600E6B: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u32, u32, *const u8)> = FunctionDef{address: 0x00600e6b, function_type: PhantomData};
    pub const CONSTRUCT_VECTOR_ZTHABITAT_CELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void)> = FunctionDef{address: 0x006052ce, function_type: PhantomData};
    pub const STORE40_ZTHABITAT_CELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void)> = FunctionDef{address: 0x0060559c, function_type: PhantomData};
    pub const COPY_BACKWARD_VECTOR_ZTHABITAT_CELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x006055b4, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_VECTOR_ZTHABITAT_CELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x006058e8, function_type: PhantomData};
    pub const UNINITIALIZED_FILL_N_VECTOR_ZTHABITAT_CELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void, u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x006059d3, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_ZTHABITAT_CELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x00605abc, function_type: PhantomData};
    pub const MAKE_HEAP_0X6062A1: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u8)> = FunctionDef{address: 0x006062a1, function_type: PhantomData};
    pub const CONSTRUCT_ZTMEGATILE: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void)> = FunctionDef{address: 0x00609562, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_ZTMEGATILE: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00609688, function_type: PhantomData};
    pub const MAKE_HEAP_BFPOS_0X62322C: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const u8)> = FunctionDef{address: 0x0062322c, function_type: PhantomData};
    pub const SORT_HEAP_BFPOS_0X6234EE: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u8)> = FunctionDef{address: 0x006234ee, function_type: PhantomData};
}

// msvc_std::allocator<char> class functions
pub mod msvc_std_allocatorchar {
    use super::*;

    pub const ALLOCATOR_0X4010E4: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x004010e4, function_type: PhantomData};
    pub const ALLOCATE_0X50F48E: FunctionDef<unsafe extern "stdcall" fn(u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x0050f48e, function_type: PhantomData};
}

// msvc_std::basic_string<> class functions
pub mod msvc_std_basic_string {
    use super::*;

    pub const BASIC_STRING_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i32)> = FunctionDef{address: 0x00401a94, function_type: PhantomData};
    pub const BASIC_STRING_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i32, u32)> = FunctionDef{address: 0x00401cab, function_type: PhantomData};
    pub const BASIC_STRING_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, i32)> = FunctionDef{address: 0x00401da8, function_type: PhantomData};
    pub const SCALAR_DELETING_DESTRUCTOR_0X402385: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u8) -> *const c_void> = FunctionDef{address: 0x00402385, function_type: PhantomData};
    pub const COPY_CTOR_0X40495E: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32) -> *const u32> = FunctionDef{address: 0x0040495e, function_type: PhantomData};
    pub const ERASE_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00404b60, function_type: PhantomData};
    pub const ASSIGN_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u8, *const u8) -> *const i32> = FunctionDef{address: 0x00404c52, function_type: PhantomData};
    pub const BASIC_STRING_2: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, *const u32) -> *const i32> = FunctionDef{address: 0x00404cf4, function_type: PhantomData};
    pub const DEFAULT_CONSTRUCT_0X404D5E: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x00404d5e, function_type: PhantomData};
    pub const BASIC_STRING_3: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, i32, u32)> = FunctionDef{address: 0x00404d91, function_type: PhantomData};
    pub const CONSTRUCT_CSTR_0X40505A: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, u32) -> *const u32> = FunctionDef{address: 0x0040505a, function_type: PhantomData};
    pub const APPEND_RANGE_0X4055F1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x004055f1, function_type: PhantomData};
    pub const APPEND_RANGE_0X405C1F: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x00405c1f, function_type: PhantomData};
    pub const APPEND_RANGE_0X405CC0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, *const u8, i32) -> *const i32> = FunctionDef{address: 0x00405cc0, function_type: PhantomData};
    pub const CONSTRUCT_RESERVED_0X405D4B: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32) -> *const u32> = FunctionDef{address: 0x00405d4b, function_type: PhantomData};
    pub const APPEND_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x00405eff, function_type: PhantomData};
    pub const ASSIGN_RANGE_0X406C55: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, u32) -> *const i32> = FunctionDef{address: 0x00406c55, function_type: PhantomData};
    pub const RESIZE_0X44F13A: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, i8)> = FunctionDef{address: 0x0044f13a, function_type: PhantomData};
    pub const APPEND_FILL_0X44FFE3: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, u32) -> *const i32> = FunctionDef{address: 0x0044ffe3, function_type: PhantomData};
    pub const APPEND_CSTR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x004a7cf0, function_type: PhantomData};
    pub const OPERATOR_PLUS_CSTR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004a7f96, function_type: PhantomData};
    pub const ASSIGN_0X4AB456: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const i32> = FunctionDef{address: 0x004ab456, function_type: PhantomData};
    pub const CONSTRUCT_AT_0X4AB604: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x004ab604, function_type: PhantomData};
    pub const RFIND: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, *const i8, *const i8) -> i32> = FunctionDef{address: 0x004b2723, function_type: PhantomData};
    pub const ASSIGN_CSTR_0X4F216C: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x004f216c, function_type: PhantomData};
    pub const REPLACE_0X51202A: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, *const u32, *const u32) -> *const i32> = FunctionDef{address: 0x0051202a, function_type: PhantomData};
    pub const FIND_0X5145DC: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, i32, i32) -> i32> = FunctionDef{address: 0x005145dc, function_type: PhantomData};
}

// msvc_std::deque class functions
pub mod msvc_std_deque {
    use super::*;

    pub const PUSH_BACK_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0044c80a, function_type: PhantomData};
    pub const POP_BACK: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b37ef, function_type: PhantomData};
    pub const PUSH_BACK_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x005b3808, function_type: PhantomData};
    pub const POP_BACK_BLOCK_0X620605: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00620605, function_type: PhantomData};
}

// msvc_std::deque<GXMixerChain> class functions
pub mod msvc_std_dequegxmixerchain {
    use super::*;

    pub const INIT_0X40E4D6: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x0040e4d6, function_type: PhantomData};
    pub const DESTROY_RANGE_0X411CAD: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32, u32, u32, u32, u32, u32)> = FunctionDef{address: 0x00411cad, function_type: PhantomData};
    pub const DESTRUCTOR_0X411D6D: FunctionDef<unsafe extern "fastcall" fn(*const u32)> = FunctionDef{address: 0x00411d6d, function_type: PhantomData};
    pub const CLEAR_0X41BF8F: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041bf8f, function_type: PhantomData};
    pub const DESTRUCTOR_0X41DECC: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041decc, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X4E9408: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x004e9408, function_type: PhantomData};
    pub const ERASE_RANGE_0X4E9C4F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32, u32, u32, *const c_void, u32, u32, u32)> = FunctionDef{address: 0x004e9c4f, function_type: PhantomData};
    pub const COPY_0X4E9D37: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const i32, u32, *const i32, i32, i32, i32, u32, i32, *const c_void, *const c_void, *const c_void, *const c_void)> = FunctionDef{address: 0x004e9d37, function_type: PhantomData};
    pub const COPY_WRAPPER_0X4E9DBD: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32, u32, *const i32, i32, i32, i32, u32, i32, *const c_void, *const c_void, *const c_void, *const c_void) -> *const u32> = FunctionDef{address: 0x004e9dbd, function_type: PhantomData};
    pub const REALLOCATE_MAP_0X601E79: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i8)> = FunctionDef{address: 0x00601e79, function_type: PhantomData};
    pub const REALLOCATE_MAP_0X612ABE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32)> = FunctionDef{address: 0x00612abe, function_type: PhantomData};
}

// msvc_std::deque<UIMessage> class functions
pub mod msvc_std_dequeuimessage {
    use super::*;

    pub const POP_BACK_0X49C2CC: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0049c2cc, function_type: PhantomData};
    pub const PUSH_FRONT_0X5B2667: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32)> = FunctionDef{address: 0x005b2667, function_type: PhantomData};
}

// msvc_std::list16 class functions
pub mod msvc_std_list16 {
    use super::*;

    pub const INSERT_0X50AC50: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const i32) -> *const i32> = FunctionDef{address: 0x0050ac50, function_type: PhantomData};
}

// msvc_std::list24 class functions
pub mod msvc_std_list24 {
    use super::*;

    pub const LIST24_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00406db6, function_type: PhantomData};
    pub const LIST24_DTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0042c3c4, function_type: PhantomData};
    pub const LIST24_DTOR_0X4E0B5A: FunctionDef<unsafe extern "fastcall" fn(*const i32)> = FunctionDef{address: 0x004e0b5a, function_type: PhantomData};
    pub const ERASE_RANGE_0X4E9311: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x004e9311, function_type: PhantomData};
}

// msvc_std::list<BFPos> class functions
pub mod msvc_std_listbfpos {
    use super::*;

    pub const CLEAR_0X440AAA: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x00440aaa, function_type: PhantomData};
}

// msvc_std::list<UBEntry> class functions
pub mod msvc_std_listubentry {
    use super::*;

    pub const INSERT_0X4F8C1A: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const i32)> = FunctionDef{address: 0x004f8c1a, function_type: PhantomData};
    pub const DEFAULT_CTOR_0X5205D8: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x005205d8, function_type: PhantomData};
}

// msvc_std::list<ZTBuildingUpgrade> class functions
pub mod msvc_std_listztbuildingupgrade {
    use super::*;

    pub const DEFAULT_CTOR_0X5903EC: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005903ec, function_type: PhantomData};
    pub const MERGE_0X5905D6: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x005905d6, function_type: PhantomData};
    pub const CLEAR_0X590632: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00590632, function_type: PhantomData};
    pub const DESTRUCTOR_0X5B0E55: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005b0e55, function_type: PhantomData};
}

// msvc_std::list<ZTShowScriptItem> class functions
pub mod msvc_std_listztshowscriptitem {
    use super::*;

    pub const INSERT_0X4B919A: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, i32)> = FunctionDef{address: 0x004b919a, function_type: PhantomData};
}

// msvc_std::list<ZTThought> class functions
pub mod msvc_std_listztthought {
    use super::*;

    pub const INSERT: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, i32) -> *const i32> = FunctionDef{address: 0x004230a6, function_type: PhantomData};
    pub const LIST_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004ed9df, function_type: PhantomData};
    pub const INSERT_RANGE: FunctionDef<unsafe extern "stdcall" fn(i32, *const i32, *const i32)> = FunctionDef{address: 0x004eda55, function_type: PhantomData};
}

// msvc_std::list<ZTUndoAction> class functions
pub mod msvc_std_listztundoaction {
    use super::*;

    pub const ERASE_0X58A667: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32)> = FunctionDef{address: 0x0058a667, function_type: PhantomData};
}

// msvc_std::list<basic_string> class functions
pub mod msvc_std_listbasic_string {
    use super::*;

    pub const INSERT_0X4D2C18: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const u32)> = FunctionDef{address: 0x004d2c18, function_type: PhantomData};
}

// msvc_std::list<uint> class functions
pub mod msvc_std_listuint {
    use super::*;

    pub const LIST_UINT_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> *const u32> = FunctionDef{address: 0x0040143b, function_type: PhantomData};
    pub const INSERT: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const i32) -> *const i32> = FunctionDef{address: 0x0040146c, function_type: PhantomData};
    pub const CLEAR_0X4017A2: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004017a2, function_type: PhantomData};
    pub const ERASE_NODE: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32)> = FunctionDef{address: 0x0040189e, function_type: PhantomData};
    pub const BEGIN: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x00404a67, function_type: PhantomData};
    pub const INSERT_RANGE_WRAPPER_0X40EFE3: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32)> = FunctionDef{address: 0x0040efe3, function_type: PhantomData};
    pub const LIST: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0040f2f8, function_type: PhantomData};
    pub const INSERT_RANGE_0X40FCA6: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32)> = FunctionDef{address: 0x0040fca6, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x00412fb8, function_type: PhantomData};
    pub const ITERATOR_POST_INC_0X41639F: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32)> = FunctionDef{address: 0x0041639f, function_type: PhantomData};
    pub const INSERT_RANGE_WRAPPER_0X471055: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32)> = FunctionDef{address: 0x00471055, function_type: PhantomData};
    pub const MERGE_0X4D7A53: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const u8)> = FunctionDef{address: 0x004d7a53, function_type: PhantomData};
    pub const DEFAULT_CTOR_0X4D7AE3: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004d7ae3, function_type: PhantomData};
    pub const INSERT_RANGE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x004f323f, function_type: PhantomData};
    pub const INSERT_RANGE_0X59F7A6: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32)> = FunctionDef{address: 0x0059f7a6, function_type: PhantomData};
    pub const COPY_CTOR_0X59F7DB: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const i32> = FunctionDef{address: 0x0059f7db, function_type: PhantomData};
}

// msvc_std::list_IVec3 class functions
pub mod msvc_std_list_ivec3 {
    use super::*;

    pub const INSERT_IVEC3: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const i32) -> *const i32> = FunctionDef{address: 0x00411013, function_type: PhantomData};
    pub const INSERT_RANGE_IVEC3: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x0043d318, function_type: PhantomData};
    pub const ERASE_RANGE_IVEC3: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00440c3c, function_type: PhantomData};
}

// msvc_std::list_UpdateGroup class functions
pub mod msvc_std_list_updategroup {
    use super::*;

    pub const INSERT_UPDATE_GROUP: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const i32)> = FunctionDef{address: 0x0060bf34, function_type: PhantomData};
    pub const LIST_UPDATE_GROUP_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00626961, function_type: PhantomData};
}

// msvc_std::list_UpdateItem class functions
pub mod msvc_std_list_updateitem {
    use super::*;

    pub const LIST_DELETER_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x006267d9, function_type: PhantomData};
}

// msvc_std::list_ZTBuildingUpgrade class functions
pub mod msvc_std_list_ztbuildingupgrade {
    use super::*;

    pub const LIST_ZTBUILDING_UPGRADE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x004bbec4, function_type: PhantomData};
    pub const INSERT_ZTBUILDING_UPGRADE: FunctionDef<unsafe extern "stdcall" fn(*const i32, i32, *const u32)> = FunctionDef{address: 0x005902e7, function_type: PhantomData};
    pub const ERASE_ZTBUILDING_UPGRADE: FunctionDef<unsafe extern "stdcall" fn(*const i32, *const i32)> = FunctionDef{address: 0x00594f83, function_type: PhantomData};
    pub const LIST_ZTBUILDING_UPGRADE_REFILL_TAIL: FunctionDef<unsafe extern "fastcall" fn(u32, i32, u32, u32, i32)> = FunctionDef{address: 0x0059c3b2, function_type: PhantomData};
}

// msvc_std::map<BFConfigKey> class functions
pub mod msvc_std_mapbfconfigkey {
    use super::*;

    pub const DESTRUCTOR_0X5FE6A2: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005fe6a2, function_type: PhantomData};
}

// msvc_std::map<BFConfigSection> class functions
pub mod msvc_std_mapbfconfigsection {
    use super::*;

    pub const CLEAR_0X401E85: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00401e85, function_type: PhantomData};
    pub const DESTRUCTOR_0X4AB2F7: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004ab2f7, function_type: PhantomData};
}

// msvc_std::map<basic_string,BFScenarioInfo> class functions
pub mod msvc_std_mapbasic_string_bfscenarioinfo {
    use super::*;

    pub const INSERT_HINT_0X524C9F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const u8)> = FunctionDef{address: 0x00524c9f, function_type: PhantomData};
    pub const INSERT_0X524D45: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u8)> = FunctionDef{address: 0x00524d45, function_type: PhantomData};
    pub const BUYNODE_0X524D7D: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> *const u32> = FunctionDef{address: 0x00524d7d, function_type: PhantomData};
    pub const MAP: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> *const u32> = FunctionDef{address: 0x00525e40, function_type: PhantomData};
    pub const INSERT_HINT_TAIL_0X5B956C: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005b956c, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X600131: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> *const u32> = FunctionDef{address: 0x00600131, function_type: PhantomData};
}

// msvc_std::map<basic_string,GXRGB> class functions
pub mod msvc_std_mapbasic_string_gxrgb {
    use super::*;

    pub const INSERT_HINT_0X52101A: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, *const i8, *const u8)> = FunctionDef{address: 0x0052101a, function_type: PhantomData};
    pub const INSERT_HINT_WRAPPER_0X5210C0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const i8, *const u8)> = FunctionDef{address: 0x005210c0, function_type: PhantomData};
}

// msvc_std::map<basic_string,T> class functions
pub mod msvc_std_mapbasic_string_t {
    use super::*;

    pub const LOWER_BOUND_0X4053E4: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u8)> = FunctionDef{address: 0x004053e4, function_type: PhantomData};
}

// msvc_std::map<basic_string,ZTItem*> class functions
pub mod msvc_std_mapbasic_string_ztitem {
    use super::*;

    pub const ERASE_SUBTREE_0X57D494: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d494, function_type: PhantomData};
    pub const ERASE_RANGE_0X57D4EE: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0057d4ee, function_type: PhantomData};
    pub const ERASE_RANGE_WRAPPER_0X57D561: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0057d561, function_type: PhantomData};
    pub const ERASE_RANGE_TAIL_0X5EE71F: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u8)> = FunctionDef{address: 0x005ee71f, function_type: PhantomData};
}

// msvc_std::map<cstr> class functions
pub mod msvc_std_mapcstr {
    use super::*;

    pub const FIND_NOCASE_0X403591: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const u8)> = FunctionDef{address: 0x00403591, function_type: PhantomData};
}

// msvc_std::map<int,basic_string> class functions
pub mod msvc_std_mapint_basic_string {
    use super::*;

    pub const INSERT_HINT_0X519FB2: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, *const i8, *const i32)> = FunctionDef{address: 0x00519fb2, function_type: PhantomData};
    pub const INSERT_HINT_WRAPPER_0X51A040: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const i8, *const i32)> = FunctionDef{address: 0x0051a040, function_type: PhantomData};
}

// msvc_std::map<int> class functions
pub mod msvc_std_mapint {
    use super::*;

    pub const FIND_0X40152B: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32)> = FunctionDef{address: 0x0040152b, function_type: PhantomData};
}

// msvc_std::map<int_float> class functions
pub mod msvc_std_mapint_float {
    use super::*;

    pub const FIND: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32)> = FunctionDef{address: 0x0040101a, function_type: PhantomData};
    pub const OPERATOR_INDEX: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const i8> = FunctionDef{address: 0x0040199b, function_type: PhantomData};
    pub const TREE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8, *const u8) -> *const u32> = FunctionDef{address: 0x00404b91, function_type: PhantomData};
    pub const INSERT_HINT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, *const i8, *const i32)> = FunctionDef{address: 0x00409fa1, function_type: PhantomData};
    pub const INSERT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const i8, *const i32) -> *const u32> = FunctionDef{address: 0x0040a01d, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32)> = FunctionDef{address: 0x0041e7bd, function_type: PhantomData};
    pub const CLEAR_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0041e7f6, function_type: PhantomData};
    pub const CLEAR_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004461cd, function_type: PhantomData};
    pub const MAP: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0047de0c, function_type: PhantomData};
    pub const TREE_COPY_DUP: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const u32> = FunctionDef{address: 0x004bfbc3, function_type: PhantomData};
    pub const TREE_COPY: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const u32> = FunctionDef{address: 0x004dbe34, function_type: PhantomData};
    pub const MAPIF_COPY_DD33A: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const u32> = FunctionDef{address: 0x004dd33a, function_type: PhantomData};
    pub const INSERT_UNIQUE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i8, *const i32) -> *const i8> = FunctionDef{address: 0x005a188c, function_type: PhantomData};
    pub const INSERT_HINT_TAIL: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005c0bd8, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, u32) -> *const u32> = FunctionDef{address: 0x00604f2d, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x00608e51, function_type: PhantomData};
}

// msvc_std::map<int_habitatsuitability> class functions
pub mod msvc_std_mapint_habitatsuitability {
    use super::*;

    pub const TREE_DTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x0044616d, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x00446370, function_type: PhantomData};
    pub const TREE: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32, *const i8) -> *const u32> = FunctionDef{address: 0x004466d9, function_type: PhantomData};
    pub const INSERT: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const i8, *const i32) -> *const u32> = FunctionDef{address: 0x004469e5, function_type: PhantomData};
    pub const INSERT_WRAPPER: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const i8, *const i32) -> *const u32> = FunctionDef{address: 0x00446ab3, function_type: PhantomData};
    pub const OPERATOR_INDEX: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> i32> = FunctionDef{address: 0x004470e7, function_type: PhantomData};
    pub const INSERT_HINT_TAIL: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005c809f, function_type: PhantomData};
    pub const INSERT_UNIQUE: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i8, *const i32) -> *const i8> = FunctionDef{address: 0x00605d94, function_type: PhantomData};
}

// msvc_std::map<int_int> class functions
pub mod msvc_std_mapint_int {
    use super::*;

    pub const TREE_COPY: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x0046294a, function_type: PhantomData};
    pub const TREE_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x00462ab0, function_type: PhantomData};
    pub const DESTRUCTOR_0X46329D: FunctionDef<unsafe extern "thiscall" fn(*const i32)> = FunctionDef{address: 0x0046329d, function_type: PhantomData};
    pub const TREE_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const i32) -> *const u32> = FunctionDef{address: 0x004beef1, function_type: PhantomData};
}

// msvc_std::map<string,CheatNameEntry> class functions
pub mod msvc_std_mapstring_cheatnameentry {
    use super::*;

    pub const FIND_0X449560: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u8)> = FunctionDef{address: 0x00449560, function_type: PhantomData};
}

// msvc_std::map<string> class functions
pub mod msvc_std_mapstring {
    use super::*;

    pub const OPERATOR_INDEX_0X452996: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> *const i8> = FunctionDef{address: 0x00452996, function_type: PhantomData};
    pub const OPERATOR_INDEX_0X490AB2: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> i32> = FunctionDef{address: 0x00490ab2, function_type: PhantomData};
}

// msvc_std::map<uint,ZTShowUnitTypeInfo> class functions
pub mod msvc_std_mapuint_ztshowunittypeinfo {
    use super::*;

    pub const OPERATOR_INDEX_0X5A997F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x005a997f, function_type: PhantomData};
    pub const INSERT_0X5ABE74: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u32)> = FunctionDef{address: 0x005abe74, function_type: PhantomData};
}

// msvc_std::map<uint_char> class functions
pub mod msvc_std_mapuint_char {
    use super::*;

    pub const OPERATOR_INDEX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i8> = FunctionDef{address: 0x004a15cb, function_type: PhantomData};
    pub const ERASE_KEY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0058bcf2, function_type: PhantomData};
}

// msvc_std::map<uint_tileterrain> class functions
pub mod msvc_std_mapuint_tileterrain {
    use super::*;

    pub const INSERT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u32) -> *const u32> = FunctionDef{address: 0x00459342, function_type: PhantomData};
    pub const INSERT_WRAPPER: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u32) -> *const u32> = FunctionDef{address: 0x004593be, function_type: PhantomData};
    pub const INSERT_HINT_TAIL: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005bcf39, function_type: PhantomData};
    pub const INSERT_UNIQUE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u32) -> *const i8> = FunctionDef{address: 0x00600613, function_type: PhantomData};
}

// msvc_std::map<ushort,string> class functions
pub mod msvc_std_mapushort_string {
    use super::*;

    pub const OPERATOR_INDEX_0X5A7DF7: FunctionDef<unsafe extern "thiscall" fn(*const u16, *const u16) -> *const i8> = FunctionDef{address: 0x005a7df7, function_type: PhantomData};
}

// msvc_std::map<ushort,u32> class functions
pub mod msvc_std_mapushort_u32 {
    use super::*;

    pub const OPERATOR_INDEX_0X5A7D8C: FunctionDef<unsafe extern "thiscall" fn(*const u16, *const u16) -> *const i8> = FunctionDef{address: 0x005a7d8c, function_type: PhantomData};
}

// msvc_std::map_string_word class functions
pub mod msvc_std_map_string_word {
    use super::*;

    pub const INSERT_0X40ACB3: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> *const u32> = FunctionDef{address: 0x0040acb3, function_type: PhantomData};
}

// msvc_std::pair<> class functions
pub mod msvc_std_pair {
    use super::*;

    pub const CONSTRUCT_0X40B332: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x0040b332, function_type: PhantomData};
    pub const CONSTRUCT_0X40B6F6: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x0040b6f6, function_type: PhantomData};
}

// msvc_std::pair<basic_string,BFScenarioInfo> class functions
pub mod msvc_std_pairbasic_string_bfscenarioinfo {
    use super::*;

    pub const PAIR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32) -> *const u32> = FunctionDef{address: 0x005249e6, function_type: PhantomData};
    pub const PAIR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00524ae2, function_type: PhantomData};
    pub const COPY_CTOR_0X524F32: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x00524f32, function_type: PhantomData};
}

// msvc_std::pair<basic_string,GXRGB> class functions
pub mod msvc_std_pairbasic_string_gxrgb {
    use super::*;

    pub const COPY_CTOR_0X520E96: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x00520e96, function_type: PhantomData};
}

// msvc_std::pair<char*,map<BFConfigKey>> class functions
pub mod msvc_std_pairchar_mapbfconfigkey {
    use super::*;

    pub const SCALAR_DELETING_DESTRUCTOR_0X40A970: FunctionDef<unsafe extern "thiscall" fn(*const i8, u8) -> u32> = FunctionDef{address: 0x0040a970, function_type: PhantomData};
}

// msvc_std::pair<char*,vector<char*>> class functions
pub mod msvc_std_pairchar_vectorchar {
    use super::*;

    pub const SCALAR_DELETING_DESTRUCTOR_0X40AA2F: FunctionDef<unsafe extern "thiscall" fn(*const i8, u8) -> u32> = FunctionDef{address: 0x0040aa2f, function_type: PhantomData};
}

// msvc_std::pair<int,basic_string> class functions
pub mod msvc_std_pairint_basic_string {
    use super::*;

    pub const COPY_CTOR_0X51A268: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> *const u32> = FunctionDef{address: 0x0051a268, function_type: PhantomData};
}

// msvc_std::pair<int_float> class functions
pub mod msvc_std_pairint_float {
    use super::*;

    pub const PAIR: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00403192, function_type: PhantomData};
}

// msvc_std::pair<iterator,bool> class functions
pub mod msvc_std_pairiterator_bool {
    use super::*;

    pub const PAIR_0: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32) -> *const u32> = FunctionDef{address: 0x004030f0, function_type: PhantomData};
    pub const PAIR_1: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32, *const u8) -> *const u32> = FunctionDef{address: 0x00404a51, function_type: PhantomData};
}

// msvc_std::pair<string,GXLLEAnimSet> class functions
pub mod msvc_std_pairstring_gxlleanimset {
    use super::*;

    pub const DESTRUCTOR_0X40C08D: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040c08d, function_type: PhantomData};
    pub const COPY_CTOR_0X40C2F6: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0040c2f6, function_type: PhantomData};
}

// msvc_std::pair<string,u32> class functions
pub mod msvc_std_pairstring_u32 {
    use super::*;

    pub const COPY_CTOR_0X40EF7A: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0040ef7a, function_type: PhantomData};
}

// msvc_std::pair<uint,ZTShowUnitTypeInfo> class functions
pub mod msvc_std_pairuint_ztshowunittypeinfo {
    use super::*;

    pub const COPY_CTOR_0X5AC173: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x005ac173, function_type: PhantomData};
}

// msvc_std::pair<uint,uint> class functions
pub mod msvc_std_pairuint_uint {
    use super::*;

    pub const CONSTRUCT_0X411192: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x00411192, function_type: PhantomData};
}

// msvc_std::pair<ushort,string> class functions
pub mod msvc_std_pairushort_string {
    use super::*;

    pub const COPY_CTOR_0X5A7FA4: FunctionDef<unsafe extern "thiscall" fn(*const u16, *const i16) -> *const u32> = FunctionDef{address: 0x005a7fa4, function_type: PhantomData};
    pub const CONSTRUCT_0X60E454: FunctionDef<unsafe extern "cdecl" fn(*const u16, *const u16)> = FunctionDef{address: 0x0060e454, function_type: PhantomData};
}

// msvc_std::set<BFHelpTopic> class functions
pub mod msvc_std_setbfhelptopic {
    use super::*;

    pub const SET_BFHELP_TOPIC: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8) -> *const u32> = FunctionDef{address: 0x00513a2d, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X513B63: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const i8) -> *const u32> = FunctionDef{address: 0x00513b63, function_type: PhantomData};
}

// msvc_std::set<ZTAnimal*> class functions
pub mod msvc_std_setztanimal {
    use super::*;

    pub const INSERT_UNIQUE_0X453BCC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const c_void) -> *const i8> = FunctionDef{address: 0x00453bcc, function_type: PhantomData};
    pub const ERASE_RANGE_0X4FE4AF: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x004fe4af, function_type: PhantomData};
    pub const LOWER_BOUND_0X4FE4F5: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32) -> *const i32> = FunctionDef{address: 0x004fe4f5, function_type: PhantomData};
    pub const UPPER_BOUND_0X4FE532: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const c_void) -> *const i32> = FunctionDef{address: 0x004fe532, function_type: PhantomData};
}

// msvc_std::set<ZTHabitat> class functions
pub mod msvc_std_setzthabitat {
    use super::*;

    pub const SET_ZTHABITAT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0041620d, function_type: PhantomData};
}

// msvc_std::set<ptr> class functions
pub mod msvc_std_setptr {
    use super::*;

    pub const CLEAR_0X508BCC: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00508bcc, function_type: PhantomData};
    pub const INSERT_0X5B355E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u32) -> *const i8> = FunctionDef{address: 0x005b355e, function_type: PhantomData};
}

// msvc_std::set<string> class functions
pub mod msvc_std_setstring {
    use super::*;

    pub const INSERT_0X537D5F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> *const u32> = FunctionDef{address: 0x00537d5f, function_type: PhantomData};
    pub const CLEAR_0X5381FD: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005381fd, function_type: PhantomData};
    pub const INSERT_0X607AB7: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x00607ab7, function_type: PhantomData};
    pub const FIND_0X607B9A: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u8)> = FunctionDef{address: 0x00607b9a, function_type: PhantomData};
    pub const INSERT_AT_0X6085CE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, i32, *const u8)> = FunctionDef{address: 0x006085ce, function_type: PhantomData};
}

// msvc_std::set_cstr class functions
pub mod msvc_std_set_cstr {
    use super::*;

    pub const SET_CSTR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004630d2, function_type: PhantomData};
    pub const SET_CSTR_COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004b9db8, function_type: PhantomData};
    pub const INSERT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u8) -> *const i8> = FunctionDef{address: 0x004ba0ce, function_type: PhantomData};
}

// msvc_std::std_vector<std_pair<BFTile_BFTile>> class functions
pub mod msvc_std_std_vectorstd_pairbftile_bftile {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x0041740b, function_type: PhantomData};
    pub const VECTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, u32) -> *const u32> = FunctionDef{address: 0x005b2cea, function_type: PhantomData};
}

// msvc_std::tree class functions
pub mod msvc_std_tree {
    use super::*;

    pub const ITERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00401000, function_type: PhantomData};
    pub const ITERATOR_DEREF: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004017d8, function_type: PhantomData};
    pub const FIND_0X4031B1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u32) -> *const i32> = FunctionDef{address: 0x004031b1, function_type: PhantomData};
    pub const ITERATOR_POST_INC_0X427950: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x00427950, function_type: PhantomData};
    pub const INSERT_AT_0X4ABE28: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, i32, *const c_void)> = FunctionDef{address: 0x004abe28, function_type: PhantomData};
    pub const CLEAR_0X4EB260: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004eb260, function_type: PhantomData};
    pub const FIND_USHORT_0X5ABA2D: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u16)> = FunctionDef{address: 0x005aba2d, function_type: PhantomData};
    pub const ERASE_RANGE_0X617363: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x00617363, function_type: PhantomData};
    pub const UPPER_BOUND_0X620A3E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x00620a3e, function_type: PhantomData};
}

// msvc_std::tree20 class functions
pub mod msvc_std_tree20 {
    use super::*;

    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0041e995, function_type: PhantomData};
    pub const ERASE_RANGE_0X47F895: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0047f895, function_type: PhantomData};
    pub const ERASE_KEY_0X47F919: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> i32> = FunctionDef{address: 0x0047f919, function_type: PhantomData};
    pub const CLEAR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004ba427, function_type: PhantomData};
    pub const DESTROY: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004f21c8, function_type: PhantomData};
    pub const CLEAR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00503875, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X514998: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u16) -> *const i8> = FunctionDef{address: 0x00514998, function_type: PhantomData};
    pub const ERASE_SUBTREE_0X60E042: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0060e042, function_type: PhantomData};
}

// msvc_std::tree24 class functions
pub mod msvc_std_tree24 {
    use super::*;

    pub const CLEAR_0X4024C3: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004024c3, function_type: PhantomData};
    pub const DESTRUCTOR_0X4024D3: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004024d3, function_type: PhantomData};
    pub const TREE24_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00404fd6, function_type: PhantomData};
    pub const CLEAR_0X40DA57: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040da57, function_type: PhantomData};
    pub const TREE24_CTOR_TAIL_0X4491E3: FunctionDef<unsafe extern "fastcall" fn(u32, i32, u32, u32, i32)> = FunctionDef{address: 0x004491e3, function_type: PhantomData};
    pub const CLEAR_0X4533AC: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004533ac, function_type: PhantomData};
    pub const CLEAR_0: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0045eccf, function_type: PhantomData};
    pub const CLEAR_0X49359A: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0049359a, function_type: PhantomData};
    pub const INSERT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u32)> = FunctionDef{address: 0x004aa9d7, function_type: PhantomData};
    pub const COPY_CTOR_0X4C973F: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004c973f, function_type: PhantomData};
    pub const CLEAR_0X57D455: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d455, function_type: PhantomData};
    pub const LOWER_BOUND_0X59F659: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const u16)> = FunctionDef{address: 0x0059f659, function_type: PhantomData};
    pub const ERASE_RANGE_0X5AAC1A: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x005aac1a, function_type: PhantomData};
    pub const INSERT_HINT_0X5AB9F5: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u16)> = FunctionDef{address: 0x005ab9f5, function_type: PhantomData};
    pub const CLEAR_1: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00605d3d, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X60A97B: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u16) -> *const i8> = FunctionDef{address: 0x0060a97b, function_type: PhantomData};
}

// msvc_std::tree28 class functions
pub mod msvc_std_tree28 {
    use super::*;

    pub const EQUAL_RANGE_0X41AB6E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32)> = FunctionDef{address: 0x0041ab6e, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X41C89A: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8) -> u32> = FunctionDef{address: 0x0041c89a, function_type: PhantomData};
    pub const ERASE_0X41E654: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x0041e654, function_type: PhantomData};
    pub const ERASE_WRAPPER_0X41E68E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x0041e68e, function_type: PhantomData};
}

// msvc_std::tree32 class functions
pub mod msvc_std_tree32 {
    use super::*;

    pub const TREE32_FLAG: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, u32) -> *const u32> = FunctionDef{address: 0x00401e21, function_type: PhantomData};
    pub const TREE32_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x00409a84, function_type: PhantomData};
    pub const ERASE_NODE_STRING_0X40A72E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x0040a72e, function_type: PhantomData};
    pub const ERASE_SUBTREE_0X40A959: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x0040a959, function_type: PhantomData};
    pub const ALLOC_NODE_COPY_0X40AC02: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> *const u32> = FunctionDef{address: 0x0040ac02, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X40B1B9: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u8) -> *const i8> = FunctionDef{address: 0x0040b1b9, function_type: PhantomData};
    pub const TREE32_COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0040b585, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X40B5D4: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u8) -> *const i8> = FunctionDef{address: 0x0040b5d4, function_type: PhantomData};
    pub const INSERT_HINT_0X452737: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const u8)> = FunctionDef{address: 0x00452737, function_type: PhantomData};
    pub const INSERT_AT_0X452800: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, i32, *const u8)> = FunctionDef{address: 0x00452800, function_type: PhantomData};
    pub const TREE32_DEFAULT_0X4B3805: FunctionDef<unsafe extern "thiscall" fn(*const u32) -> *const u32> = FunctionDef{address: 0x004b3805, function_type: PhantomData};
    pub const INSERT_AT_0X5A8047: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, i32, *const u16)> = FunctionDef{address: 0x005a8047, function_type: PhantomData};
    pub const INSERT_HINT_0X5A80CB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const u16)> = FunctionDef{address: 0x005a80cb, function_type: PhantomData};
    pub const INSERT_HINT_WRAPPER_0X5A8199: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u16)> = FunctionDef{address: 0x005a8199, function_type: PhantomData};
    pub const ALLOC_NODE_COPY_0X5A81D1: FunctionDef<unsafe extern "stdcall" fn(*const u16) -> *const u32> = FunctionDef{address: 0x005a81d1, function_type: PhantomData};
    pub const INSERT_HINT_TAIL_0X5B6077: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005b6077, function_type: PhantomData};
    pub const INSERT_HINT_TAIL_0X5D2BDD: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005d2bdd, function_type: PhantomData};
    pub const INSERT_AT_TAIL_0X5D2E0B: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005d2e0b, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X60E2B3: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u16) -> *const u32> = FunctionDef{address: 0x0060e2b3, function_type: PhantomData};
}

// msvc_std::tree36 class functions
pub mod msvc_std_tree36 {
    use super::*;

    pub const CLEAR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040f5bb, function_type: PhantomData};
    pub const OPERATOR_INDEX: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const i8> = FunctionDef{address: 0x004159cf, function_type: PhantomData};
    pub const INSERT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u32) -> *const u32> = FunctionDef{address: 0x004a44e3, function_type: PhantomData};
    pub const INSERT_HINT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const u32)> = FunctionDef{address: 0x004a457b, function_type: PhantomData};
    pub const INSERT_HINT_TAIL: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005c8199, function_type: PhantomData};
    pub const INSERT_UNIQUE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u32) -> *const i8> = FunctionDef{address: 0x00605f37, function_type: PhantomData};
}

// msvc_std::tree40 class functions
pub mod msvc_std_tree40 {
    use super::*;

    pub const INSERT_EQUAL_0X40468A: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const u32)> = FunctionDef{address: 0x0040468a, function_type: PhantomData};
    pub const TREE40_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32) -> *const u32> = FunctionDef{address: 0x004ab23b, function_type: PhantomData};
}

// msvc_std::tree44 class functions
pub mod msvc_std_tree44 {
    use super::*;

    pub const CLEAR_0X57D78A: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057d78a, function_type: PhantomData};
}

// msvc_std::tree68 class functions
pub mod msvc_std_tree68 {
    use super::*;

    pub const INSERT_HINT_0X40BFC4: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const u8)> = FunctionDef{address: 0x0040bfc4, function_type: PhantomData};
    pub const INSERT_HINT_WRAPPER_0X40C055: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8, *const u8)> = FunctionDef{address: 0x0040c055, function_type: PhantomData};
    pub const INSERT_AT_0X40C217: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, i32, i32, *const u8)> = FunctionDef{address: 0x0040c217, function_type: PhantomData};
    pub const ERASE_0X49B9BA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8)> = FunctionDef{address: 0x0049b9ba, function_type: PhantomData};
    pub const ERASE_RANGE_0X49BA64: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, i32)> = FunctionDef{address: 0x0049ba64, function_type: PhantomData};
    pub const ERASE_KEY_0X49BAAA: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> i32> = FunctionDef{address: 0x0049baaa, function_type: PhantomData};
    pub const ALLOC_NODE_COPY_0X4BFDEF: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> *const u32> = FunctionDef{address: 0x004bfdef, function_type: PhantomData};
    pub const DESTROY_SUBTREE_0X57DBCB: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0057dbcb, function_type: PhantomData};
    pub const INSERT_TAIL_0X5B8B03: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x005b8b03, function_type: PhantomData};
    pub const INSERT_UNIQUE_0X5FFA6A: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u8) -> *const u32> = FunctionDef{address: 0x005ffa6a, function_type: PhantomData};
    pub const DESTROY_NODE_0X5FFC4C: FunctionDef<unsafe extern "stdcall" fn(*const u32)> = FunctionDef{address: 0x005ffc4c, function_type: PhantomData};
}

// msvc_std::tree72 class functions
pub mod msvc_std_tree72 {
    use super::*;

    pub const TREE72_COPY: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004c9428, function_type: PhantomData};
    pub const TREE72_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8) -> *const u32> = FunctionDef{address: 0x004cc976, function_type: PhantomData};
    pub const INSERT_0X5ABDE6: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i8, *const i8, *const u32)> = FunctionDef{address: 0x005abde6, function_type: PhantomData};
}

// msvc_std::tree80 class functions
pub mod msvc_std_tree80 {
    use super::*;

    pub const ERASE_SUBTREE_0X504FEC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void)> = FunctionDef{address: 0x00504fec, function_type: PhantomData};
}

// msvc_std::vector12 class functions
pub mod msvc_std_vector12 {
    use super::*;

    pub const COPY_CTOR_0X61406D: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0061406d, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X6143F6: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x006143f6, function_type: PhantomData};
}

// msvc_std::vector<AmbientAnim> class functions
pub mod msvc_std_vectorambientanim {
    use super::*;

    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004fca44, function_type: PhantomData};
    pub const CONSTRUCT_ELEMENT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x004fce16, function_type: PhantomData};
}

// msvc_std::vector<BFConfigFile> class functions
pub mod msvc_std_vectorbfconfigfile {
    use super::*;

    pub const RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const c_void)> = FunctionDef{address: 0x0058e184, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x0058e1c6, function_type: PhantomData};
}

// msvc_std::vector<BFEvent> class functions
pub mod msvc_std_vectorbfevent {
    use super::*;

    pub const VECTOR_N_0X4F2481: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32) -> *const u32> = FunctionDef{address: 0x004f2481, function_type: PhantomData};
    pub const ALLOCATE_AND_COPY: FunctionDef<unsafe extern "stdcall" fn(u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x00602c8b, function_type: PhantomData};
}

// msvc_std::vector<BFPos> class functions
pub mod msvc_std_vectorbfpos {
    use super::*;

    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0043d34d, function_type: PhantomData};
}

// msvc_std::vector<BFTerrainTypeInfo> class functions
pub mod msvc_std_vectorbfterraintypeinfo {
    use super::*;

    pub const RESIZE_0X523EFF: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, i32) -> *const i16> = FunctionDef{address: 0x00523eff, function_type: PhantomData};
    pub const INSERT_N_0X523F6D: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, i32, *const u32)> = FunctionDef{address: 0x00523f6d, function_type: PhantomData};
}

// msvc_std::vector<FileFindEntry> class functions
pub mod msvc_std_vectorfilefindentry {
    use super::*;

    pub const ERASE_RANGE_0X529D8C: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00529d8c, function_type: PhantomData};
    pub const INSERT_N_0X52A6B7: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0052a6b7, function_type: PhantomData};
    pub const INSERT_OVERFLOW_0X52AB2C: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0052ab2c, function_type: PhantomData};
}

// msvc_std::vector<GXCanvas> class functions
pub mod msvc_std_vectorgxcanvas {
    use super::*;

    pub const RESIZE_0X4B33FA: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, i32) -> *const i32> = FunctionDef{address: 0x004b33fa, function_type: PhantomData};
    pub const INSERT_N_0X4B36C2: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, i32, *const u32)> = FunctionDef{address: 0x004b36c2, function_type: PhantomData};
}

// msvc_std::vector<GXLLEAnim> class functions
pub mod msvc_std_vectorgxlleanim {
    use super::*;

    pub const DESTROY_RANGE_0X4F2665: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32)> = FunctionDef{address: 0x004f2665, function_type: PhantomData};
}

// msvc_std::vector<GXMixerLink> class functions
pub mod msvc_std_vectorgxmixerlink {
    use super::*;

    pub const FREE_BUFFER_0X402970: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402970, function_type: PhantomData};
    pub const PUSH_BACK_0X40DFE1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x0040dfe1, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32)> = FunctionDef{address: 0x0040e6c1, function_type: PhantomData};
    pub const DESTRUCTOR_0X411C0F: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00411c0f, function_type: PhantomData};
    pub const COPY_CTOR_0X4A047E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004a047e, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X4B1DAB: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x004b1dab, function_type: PhantomData};
    pub const SCALAR_DELETING_DESTRUCTOR_0X58C3AE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const i32> = FunctionDef{address: 0x0058c3ae, function_type: PhantomData};
    pub const CONSTRUCT_0X612956: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32)> = FunctionDef{address: 0x00612956, function_type: PhantomData};
}

// msvc_std::vector<GXRGB> class functions
pub mod msvc_std_vectorgxrgb {
    use super::*;

    pub const SCALAR_DELETING_DESTRUCTOR_0X4F25A5: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const c_void> = FunctionDef{address: 0x004f25a5, function_type: PhantomData};
}

// msvc_std::vector<ImageWithOffset> class functions
pub mod msvc_std_vectorimagewithoffset {
    use super::*;

    pub const ERASE_0X4AEE25: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004aee25, function_type: PhantomData};
    pub const PUSH_BACK_0X4AF7AF: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x004af7af, function_type: PhantomData};
}

// msvc_std::vector<ZTAdvTerrainType> class functions
pub mod msvc_std_vectorztadvterraintype {
    use super::*;

    pub const VECTOR: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x004460ef, function_type: PhantomData};
    pub const VECTOR_N: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, u32) -> *const u32> = FunctionDef{address: 0x0044653b, function_type: PhantomData};
}

// msvc_std::vector<ZTExpansionData> class functions
pub mod msvc_std_vectorztexpansiondata {
    use super::*;

    pub const RESIZE_0X5277F1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, *const u32) -> *const u32> = FunctionDef{address: 0x005277f1, function_type: PhantomData};
}

// msvc_std::vector<ZTHabitatCell> class functions
pub mod msvc_std_vectorzthabitatcell {
    use super::*;

    pub const RESIZE_0X4C85DA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32)> = FunctionDef{address: 0x004c85da, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32)> = FunctionDef{address: 0x004c8c76, function_type: PhantomData};
    pub const COPY_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x004c8e92, function_type: PhantomData};
    pub const VECTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00504aec, function_type: PhantomData};
    pub const FREE_BUFFER_0X58E81A: FunctionDef<unsafe extern "fastcall" fn(*const c_void)> = FunctionDef{address: 0x0058e81a, function_type: PhantomData};
    pub const VECTOR_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x00604d54, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x0060538c, function_type: PhantomData};
}

// msvc_std::vector<ZTHabitatSpeciesRatingCacheEntry> class functions
pub mod msvc_std_vectorzthabitatspeciesratingcacheentry {
    use super::*;

    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32) -> *const i32> = FunctionDef{address: 0x004dbbff, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x004dd1ea, function_type: PhantomData};
}

// msvc_std::vector<ZTMegatile> class functions
pub mod msvc_std_vectorztmegatile {
    use super::*;

    pub const INSERT_N_0X4C8489: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, u32, *const c_void)> = FunctionDef{address: 0x004c8489, function_type: PhantomData};
    pub const INSERT_N_REALLOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32)> = FunctionDef{address: 0x004c8962, function_type: PhantomData};
    pub const COPY_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x004c8c05, function_type: PhantomData};
    pub const DESTROY_RANGE_0X5043D9: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void)> = FunctionDef{address: 0x005043d9, function_type: PhantomData};
    pub const VECTOR_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x00609158, function_type: PhantomData};
    pub const OPERATOR_ASSIGN: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void) -> *const c_void> = FunctionDef{address: 0x00609331, function_type: PhantomData};
}

// msvc_std::vector<ZTTankWallDrawRecord> class functions
pub mod msvc_std_vectorzttankwalldrawrecord {
    use super::*;

    pub const FREE_BUFFER: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x0041218b, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32)> = FunctionDef{address: 0x0044ace6, function_type: PhantomData};
    pub const PUSH_BACK: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32)> = FunctionDef{address: 0x0044af96, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0045ac5d, function_type: PhantomData};
}

// msvc_std::vector<basic_string> class functions
pub mod msvc_std_vectorbasic_string {
    use super::*;

    pub const DESTRUCTOR_0X402466: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x00402466, function_type: PhantomData};
    pub const INSERT_0X406DE7: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, u32)> = FunctionDef{address: 0x00406de7, function_type: PhantomData};
    pub const ERASE_RANGE_0X410AC3: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00410ac3, function_type: PhantomData};
    pub const COPY_CTOR_0X4C661E: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x004c661e, function_type: PhantomData};
    pub const RESIZE_0X4D2C90: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const i32)> = FunctionDef{address: 0x004d2c90, function_type: PhantomData};
    pub const PUSH_BACK_0X4FCEF5: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32)> = FunctionDef{address: 0x004fcef5, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X524BC7: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x00524bc7, function_type: PhantomData};
    pub const INSERT_RANGE_0X529F78: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x00529f78, function_type: PhantomData};
}

// msvc_std::vector<bool> class functions
pub mod msvc_std_vectorbool {
    use super::*;

    pub const BIT_AT_0X4A1C50: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const c_void, i32) -> *const c_void> = FunctionDef{address: 0x004a1c50, function_type: PhantomData};
}

// msvc_std::vector<byte> class functions
pub mod msvc_std_vectorbyte {
    use super::*;

    pub const VECTORBYTE: FunctionDef<unsafe extern "thiscall" fn(*const u8, *const u32)> = FunctionDef{address: 0x00401d2d, function_type: PhantomData};
}

// msvc_std::vector<int3> class functions
pub mod msvc_std_vectorint3 {
    use super::*;

    pub const RESIZE_0X4C16BB: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32, *const u32)> = FunctionDef{address: 0x004c16bb, function_type: PhantomData};
}

// msvc_std::vector<int> class functions
pub mod msvc_std_vectorint {
    use super::*;

    pub const BUY_40190A: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x0040190a, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32, *const u32, u32)> = FunctionDef{address: 0x00402119, function_type: PhantomData};
    pub const BUY: FunctionDef<unsafe extern "thiscall" fn(*const i32, i32, u32) -> *const u32> = FunctionDef{address: 0x00405270, function_type: PhantomData};
    pub const VECTORINT_0: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x0040b160, function_type: PhantomData};
    pub const PUSH_BACK: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const u32)> = FunctionDef{address: 0x00433a7d, function_type: PhantomData};
    pub const VECTORINT_1: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x004ab1ae, function_type: PhantomData};
    pub const RESIZE_0X4BB471: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32, *const i32)> = FunctionDef{address: 0x004bb471, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X4D3CAB: FunctionDef<unsafe extern "thiscall" fn(*const i32, *const i32) -> *const u32> = FunctionDef{address: 0x004d3cab, function_type: PhantomData};
    pub const INSERT_N_FILL: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8)> = FunctionDef{address: 0x005f470c, function_type: PhantomData};
}

// msvc_std::vector<mapInfo_t> class functions
pub mod msvc_std_vectormapinfo_t {
    use super::*;

    pub const INSERT_N_0X513354: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x00513354, function_type: PhantomData};
    pub const ERASE_RANGE_0X513B14: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i32) -> *const u32> = FunctionDef{address: 0x00513b14, function_type: PhantomData};
}

// msvc_std::vector<pair<uint,uint>> class functions
pub mod msvc_std_vectorpairuint_uint {
    use super::*;

    pub const RESIZE_0X464D66: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x00464d66, function_type: PhantomData};
}

// msvc_std::vector<ptr> class functions
pub mod msvc_std_vectorptr {
    use super::*;

    pub const RANGE_CHECK_0X4EAF15: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i16)> = FunctionDef{address: 0x004eaf15, function_type: PhantomData};
}

// msvc_std::vector<uchar3> class functions
pub mod msvc_std_vectoruchar3 {
    use super::*;

    pub const COPY_CTOR_0X45F7B3: FunctionDef<unsafe extern "thiscall" fn(*const u8, *const i32) -> *const u32> = FunctionDef{address: 0x0045f7b3, function_type: PhantomData};
    pub const DEALLOCATE_0X476710: FunctionDef<unsafe extern "stdcall" fn(*const u32, i32)> = FunctionDef{address: 0x00476710, function_type: PhantomData};
    pub const RESERVING_CTOR_0X4C1E8E: FunctionDef<unsafe extern "thiscall" fn(*const u8, i32) -> *const u32> = FunctionDef{address: 0x004c1e8e, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u8, *const u16, *const u16, *const u32)> = FunctionDef{address: 0x004c1ed6, function_type: PhantomData};
    pub const DESTRUCTOR_0X58F4D4: FunctionDef<unsafe extern "thiscall" fn(*const u8)> = FunctionDef{address: 0x0058f4d4, function_type: PhantomData};
    pub const OPERATOR_0X614B3B: FunctionDef<unsafe extern "thiscall" fn(*const u8, *const i32) -> *const i32> = FunctionDef{address: 0x00614b3b, function_type: PhantomData};
}

// msvc_std::vector<uchar> class functions
pub mod msvc_std_vectoruchar {
    use super::*;

    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u8, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x004128c5, function_type: PhantomData};
    pub const RESIZE_0X4C200C: FunctionDef<unsafe extern "thiscall" fn(*const u8, *const u32, *const u8)> = FunctionDef{address: 0x004c200c, function_type: PhantomData};
}

// msvc_std::vector<uint> class functions
pub mod msvc_std_vectoruint {
    use super::*;

    pub const ALLOCATE_COPY_0X40553C: FunctionDef<unsafe extern "stdcall" fn(u32, i32, i32)> = FunctionDef{address: 0x0040553c, function_type: PhantomData};
    pub const INSERT_N_0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0040e344, function_type: PhantomData};
    pub const ALLOCATE_COPY_0X4322C7: FunctionDef<unsafe extern "stdcall" fn(u32, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x004322c7, function_type: PhantomData};
    pub const ALLOCATE_COPY_0X4AAD75: FunctionDef<unsafe extern "stdcall" fn(u32, *const u32, i32) -> *const u32> = FunctionDef{address: 0x004aad75, function_type: PhantomData};
    pub const INSERT_N_1: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const u32)> = FunctionDef{address: 0x004bbea9, function_type: PhantomData};
    pub const OPERATOR_ASSIGN_0X61CCFE: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32) -> *const i32> = FunctionDef{address: 0x0061ccfe, function_type: PhantomData};
}

// msvc_std::vector<vector<ZTHabitatCell>> class functions
pub mod msvc_std_vectorvectorzthabitatcell {
    use super::*;

    pub const INSERT_N_REALLOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32)> = FunctionDef{address: 0x004c8d9b, function_type: PhantomData};
    pub const RESIZE_0X58E7DA: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const c_void)> = FunctionDef{address: 0x0058e7da, function_type: PhantomData};
}

// msvc_std::vector<vector<ZTMegatile>> class functions
pub mod msvc_std_vectorvectorztmegatile {
    use super::*;

    pub const ERASE_0X47CEA0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void) -> *const c_void> = FunctionDef{address: 0x0047cea0, function_type: PhantomData};
    pub const INSERT_N_REALLOC: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, *const c_void, u32)> = FunctionDef{address: 0x004c8b0e, function_type: PhantomData};
    pub const INSERT_N_0X58E9A0: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const c_void, u32, *const c_void)> = FunctionDef{address: 0x0058e9a0, function_type: PhantomData};
}

// msvc_std::vector<vector<int>> class functions
pub mod msvc_std_vectorvectorint {
    use super::*;

    pub const RESIZE_0X4BB4CD: FunctionDef<unsafe extern "thiscall" fn(*const i32, u32, *const i32)> = FunctionDef{address: 0x004bb4cd, function_type: PhantomData};
}

// msvc_std::vector<vector<uchar3>> class functions
pub mod msvc_std_vectorvectoruchar3 {
    use super::*;

    pub const RESIZE_0X4C1D0C: FunctionDef<unsafe extern "thiscall" fn(*const u8, u32, *const i32)> = FunctionDef{address: 0x004c1d0c, function_type: PhantomData};
    pub const UNINITIALIZED_FILL_N_0X58F457: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const i32) -> *const u32> = FunctionDef{address: 0x0058f457, function_type: PhantomData};
    pub const COPY_BACKWARD_0X614918: FunctionDef<unsafe extern "cdecl" fn(i32, *const i32, *const i32) -> *const i32> = FunctionDef{address: 0x00614918, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_0X615095: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const i32, *const u32) -> *const u32> = FunctionDef{address: 0x00615095, function_type: PhantomData};
}

// msvc_std::vector_GXLLEAnim class functions
pub mod msvc_std_vector_gxlleanim {
    use super::*;

    pub const INSERT_N_GXLLEANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0040bcdc, function_type: PhantomData};
    pub const INSERT_N_TAIL_0X40BD28: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, *const u32)> = FunctionDef{address: 0x0040bd28, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_GXLLEANIM: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004bff2d, function_type: PhantomData};
    pub const ERASE_GXLLEANIM: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const i32, i32) -> *const i32> = FunctionDef{address: 0x0061cad4, function_type: PhantomData};
}

// msvc_std::vector_bool class functions
pub mod msvc_std_vector_bool {
    use super::*;

    pub const END: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32)> = FunctionDef{address: 0x004c5aab, function_type: PhantomData};
    pub const BEGIN: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32) -> *const u32> = FunctionDef{address: 0x004c5acf, function_type: PhantomData};
    pub const FILL_N: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32, i32, *const i8)> = FunctionDef{address: 0x004c5ae0, function_type: PhantomData};
    pub const COPY_BITS: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, i32, i32, i32, *const u32, *const u32)> = FunctionDef{address: 0x004c5b32, function_type: PhantomData};
    pub const COPY: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, i32, i32, i32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x004c5b70, function_type: PhantomData};
    pub const INSERT_N_IMPL: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32, u32, u32, u32)> = FunctionDef{address: 0x004c5bec, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32, u32, u32, u32)> = FunctionDef{address: 0x004c5e75, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const u32, *const u32, u32, *const u32, u32)> = FunctionDef{address: 0x0060c7f5, function_type: PhantomData};
    pub const COPY_BACKWARD: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, u32, u32, u32, u32, u32) -> *const u32> = FunctionDef{address: 0x0060c85d, function_type: PhantomData};
    pub const FILL: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u32, i32, *const i8)> = FunctionDef{address: 0x0060c8b2, function_type: PhantomData};
    pub const COPY_BACKWARD_BITS: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, i32, *const u32, i32, *const u32, *const u32)> = FunctionDef{address: 0x0060c900, function_type: PhantomData};
}

// msvc_std::vector_bool_iterator class functions
pub mod msvc_std_vector_bool_iterator {
    use super::*;

    pub const OPERATOR_PLUS_EQUAL: FunctionDef<unsafe extern "thiscall" fn(*const bool, i32)> = FunctionDef{address: 0x004a9711, function_type: PhantomData};
    pub const OPERATOR_PLUS: FunctionDef<unsafe extern "thiscall" fn(*const bool, *const i32, i32)> = FunctionDef{address: 0x004c5a6f, function_type: PhantomData};
}

// msvc_std::vector_iterator class functions
pub mod msvc_std_vector_iterator {
    use super::*;

    pub const OPERATOR_EQUAL: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> u32> = FunctionDef{address: 0x0044870d, function_type: PhantomData};
    pub const OPERATOR_DEREF: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> i32> = FunctionDef{address: 0x00448723, function_type: PhantomData};
    pub const DUMMY_HOOK: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u8)> = FunctionDef{address: 0x00448729, function_type: PhantomData};
    pub const OPERATOR_NOT_EQUAL: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32) -> u32> = FunctionDef{address: 0x00498c5e, function_type: PhantomData};
    pub const OPERATOR_PP: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> *const u32> = FunctionDef{address: 0x00605cfe, function_type: PhantomData};
}

// msvc_std::vector_plain class functions
pub mod msvc_std_vector_plain {
    use super::*;

    pub const RELEASE_BUFFER: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004012ba, function_type: PhantomData};
}

// msvc_std::vector_pod<> class functions
pub mod msvc_std_vector_pod {
    use super::*;

    pub const INIT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> *const c_void> = FunctionDef{address: 0x00401070, function_type: PhantomData};
    pub const ERASE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, i32)> = FunctionDef{address: 0x00401f6e, function_type: PhantomData};
    pub const BEGIN: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u32> = FunctionDef{address: 0x00401fbe, function_type: PhantomData};
    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32, u32)> = FunctionDef{address: 0x004052d7, function_type: PhantomData};
    pub const INSERT_N_FILL_TAIL: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u8, u8, u8, u32, u8, u8, u32)> = FunctionDef{address: 0x005bce5e, function_type: PhantomData};
}

// msvc_std::vector_rec16 class functions
pub mod msvc_std_vector_rec16 {
    use super::*;

    pub const RESIZE_0X592B7B: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const u32)> = FunctionDef{address: 0x00592b7b, function_type: PhantomData};
    pub const COPY_CTOR_0X592E55: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32) -> *const u32> = FunctionDef{address: 0x00592e55, function_type: PhantomData};
}

// msvc_std::vector_slottype class functions
pub mod msvc_std_vector_slottype {
    use super::*;

    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, u32)> = FunctionDef{address: 0x0045efc6, function_type: PhantomData};
    pub const RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32)> = FunctionDef{address: 0x004c166b, function_type: PhantomData};
    pub const COPY_BACKWARD_0X6145FA: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x006145fa, function_type: PhantomData};
    pub const UNINITIALIZED_COPY_0X614D1C: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x00614d1c, function_type: PhantomData};
    pub const UNINITIALIZED_FILL_N_0X614EE1: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u32)> = FunctionDef{address: 0x00614ee1, function_type: PhantomData};
}

// msvc_std::vector_t_12 class functions
pub mod msvc_std_vector_t_12 {
    use super::*;

    pub const VECTOR_N_0X4162F6: FunctionDef<unsafe extern "thiscall" fn(*const u32, i32, *const c_void) -> *const u32> = FunctionDef{address: 0x004162f6, function_type: PhantomData};
    pub const VECTOR_N_REFILL_TAIL: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b27ea, function_type: PhantomData};
    pub const VECTOR_N_REFILL_CHAIN_LOOP: FunctionDef<unsafe extern "fastcall" fn(*const u32, *const u32, u8, u8, u8, u32, u8, u32)> = FunctionDef{address: 0x005b27f8, function_type: PhantomData};
}

// msvc_std::vector_t_152 class functions
pub mod msvc_std_vector_t_152 {
    use super::*;

    pub const RELEASE_BUFFER_0X4E0958: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x004e0958, function_type: PhantomData};
}

// msvc_std::vector_t_20 class functions
pub mod msvc_std_vector_t_20 {
    use super::*;

    pub const FREE_BUFFER_0X40DCE2: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0040dce2, function_type: PhantomData};
}

// msvc_std::vector_t_28 class functions
pub mod msvc_std_vector_t_28 {
    use super::*;

    pub const VECTOR_T_28: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x0041debf, function_type: PhantomData};
}

// msvc_std::vector_t_4 class functions
pub mod msvc_std_vector_t_4 {
    use super::*;

    pub const VECTOR_T_4: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x004012e8, function_type: PhantomData};
    pub const DESTROY_FLAG_0X4F255F: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const c_void> = FunctionDef{address: 0x004f255f, function_type: PhantomData};
}

// msvc_std::vector_vec16 class functions
pub mod msvc_std_vector_vec16 {
    use super::*;

    pub const RELEASE_BUFFER_0X47CD04: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0047cd04, function_type: PhantomData};
    pub const RESIZE_0X58E5B1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32, *const i32)> = FunctionDef{address: 0x0058e5b1, function_type: PhantomData};
    pub const INSERT_N_0X592D5C: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const i32, *const i32)> = FunctionDef{address: 0x00592d5c, function_type: PhantomData};
    pub const UNINITIALIZED_FILL_N_0X619E62: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const i32) -> *const u32> = FunctionDef{address: 0x00619e62, function_type: PhantomData};
}

// msvc_std::vector_ztbuilding_slot class functions
pub mod msvc_std_vector_ztbuilding_slot {
    use super::*;

    pub const INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, u32)> = FunctionDef{address: 0x004513c7, function_type: PhantomData};
    pub const INSERT_N_FILL_TAIL: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8, u32, u32, u32, u8, u32, u32, u32)> = FunctionDef{address: 0x005d8b9f, function_type: PhantomData};
}

// sndutil class functions
pub mod sndutil {
    use super::*;

    pub const COMPUTE_VOLUME_AND_PAN: FunctionDef<unsafe extern "cdecl" fn(*const IVec3, *const i32, *const i32)> = FunctionDef{address: 0x0043f5ba, function_type: PhantomData};
}

// tree::iterator class functions
pub mod tree_iterator {
    use super::*;

    pub const DEC: FunctionDef<unsafe extern "cdecl" fn(*const i8)> = FunctionDef{address: 0x00403103, function_type: PhantomData};
}

// vector<ZTBuildingType::SlotType> class functions
pub mod vectorztbuildingtype_slottype {
    use super::*;

    pub const FREE_BUFFER_0X5049B7: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef{address: 0x005049b7, function_type: PhantomData};
}

// Standalone functions
pub mod standalone {
    use super::*;

    pub const NULLSUB_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0040100b, function_type: PhantomData};
    pub const NULLSUB_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x0040100c, function_type: PhantomData};
    pub const MEMMOVE: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, u32) -> *const u32> = FunctionDef{address: 0x00401118, function_type: PhantomData};
    pub const VF_RETURN_TRUE_0: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u8> = FunctionDef{address: 0x00401302, function_type: PhantomData};
    pub const VF_RETURN_FALSE: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u8> = FunctionDef{address: 0x004016d1, function_type: PhantomData};
    pub const STRING_COMPARE_0X401B4C: FunctionDef<unsafe extern "cdecl" fn(*const u8, i32, *const u8, i32) -> u32> = FunctionDef{address: 0x00401b4c, function_type: PhantomData};
    pub const FIND_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_FRCQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q33STD722_TREE_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q33STD380MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING13VALUE_COMPARE_Q23STD155ALLOCATOR_Q23STD135PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD52LIST_P10ZTBUILDING_Q23STD24ALLOCATOR_P10ZTBUILDING21_GENERIC_ITERATOR0: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const i32, *const u8) -> *const i32> = FunctionDef{address: 0x00401b9f, function_type: PhantomData};
    pub const SEARCH_CONFIG_METHOD: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const u32, *const i8) -> *const u32> = FunctionDef{address: 0x00401eb1, function_type: PhantomData};
    pub const OPERATOR_DELETE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x00402629, function_type: PhantomData};
    pub const OPERATOR_NEW: FunctionDef<unsafe extern "cdecl" fn(u32) -> *const c_void> = FunctionDef{address: 0x00402a5a, function_type: PhantomData};
    pub const MEMMOVE_RANGE: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u32) -> i32> = FunctionDef{address: 0x00402d11, function_type: PhantomData};
    pub const NULLSUB_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00402e53, function_type: PhantomData};
    pub const NULLSUB_3: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00402f82, function_type: PhantomData};
    pub const CRC32: FunctionDef<unsafe extern "cdecl" fn(u32, *const u8, u32) -> u32> = FunctionDef{address: 0x004036cc, function_type: PhantomData};
    pub const BFRESOURCE_HASH_KEY: FunctionDef<unsafe extern "cdecl" fn(*const u8, u32)> = FunctionDef{address: 0x00403802, function_type: PhantomData};
    pub const FSEEK: FunctionDef<unsafe extern "cdecl" fn(*const c_void, i32, i32) -> i32> = FunctionDef{address: 0x00404102, function_type: PhantomData};
    pub const FTELL: FunctionDef<unsafe extern "cdecl" fn(*const c_void) -> i32> = FunctionDef{address: 0x00404449, function_type: PhantomData};
    pub const VF_RETURN_TRUE_1: FunctionDef<unsafe extern "thiscall" fn(*const c_void) -> u8> = FunctionDef{address: 0x00404a7e, function_type: PhantomData};
    pub const STRING_LESS_0X404A9B: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8) -> bool> = FunctionDef{address: 0x00404a9b, function_type: PhantomData};
    pub const LOAD_STRING_FROM_RESOURCE: FunctionDef<unsafe extern "stdcall" fn(u32, u32, *const u8, i32) -> i32> = FunctionDef{address: 0x00404e72, function_type: PhantomData};
    pub const NULLSUB_4: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32)> = FunctionDef{address: 0x00404fcf, function_type: PhantomData};
    pub const ATOL: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> i32> = FunctionDef{address: 0x00405199, function_type: PhantomData};
    pub const ATOI: FunctionDef<unsafe extern "cdecl" fn(*const i8) -> i32> = FunctionDef{address: 0x00405218, function_type: PhantomData};
    pub const NULLSUB_5: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004072ef, function_type: PhantomData};
    pub const NULLSUB_6: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0040733c, function_type: PhantomData};
    pub const INFLATE_BLOCKS_RESET: FunctionDef<unsafe extern "cdecl" fn(*const i32, i32, *const i32)> = FunctionDef{address: 0x0040778e, function_type: PhantomData};
    pub const INFLATE_RESET: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x004077ec, function_type: PhantomData};
    pub const INFLATE_BLOCKS: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32, i32)> = FunctionDef{address: 0x00407fd8, function_type: PhantomData};
    pub const INFLATE_CODES: FunctionDef<unsafe extern "cdecl" fn(u32, *const u8, i32)> = FunctionDef{address: 0x00408700, function_type: PhantomData};
    pub const INFLATE_FAST: FunctionDef<unsafe extern "cdecl" fn(i32, u32, i32, i32, i32, *const u8) -> u32> = FunctionDef{address: 0x00408816, function_type: PhantomData};
    pub const INFLATE_FLUSH: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32) -> i32> = FunctionDef{address: 0x00408a88, function_type: PhantomData};
    pub const INFLATE: FunctionDef<unsafe extern "cdecl" fn(*const u8, i32) -> u32> = FunctionDef{address: 0x00408c87, function_type: PhantomData};
    pub const HUFT_BUILD: FunctionDef<unsafe extern "cdecl" fn(*const i32, u32, u32, i32, i32, *const u32, *const u32, i32, *const u32, *const u32) -> u32> = FunctionDef{address: 0x004090c8, function_type: PhantomData};
    pub const INFLATE_TREES_DYNAMIC: FunctionDef<unsafe extern "cdecl" fn(u32, u32, *const i32, *const u32, *const u32, *const u32, *const u32, i32, i32) -> i32> = FunctionDef{address: 0x00409533, function_type: PhantomData};
    pub const INFLATE_TREES_BITS: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const u32, *const u32, i32, i32) -> i32> = FunctionDef{address: 0x00409630, function_type: PhantomData};
    pub const NULLSUB_7: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00409b61, function_type: PhantomData};
    pub const COPY4_MEMMOVE: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const u32) -> *const u32> = FunctionDef{address: 0x00409ca6, function_type: PhantomData};
    pub const STRSTR: FunctionDef<unsafe extern "cdecl" fn(*const i8, *const i8) -> *const i8> = FunctionDef{address: 0x00409ee3, function_type: PhantomData};
    pub const BUILD_NAME: FunctionDef<unsafe extern "cdecl" fn(*const u8, i32, i32, i32, i32, i32) -> *const u8> = FunctionDef{address: 0x0040bc0c, function_type: PhantomData};
    pub const NULLSUB_8: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0040bcc9, function_type: PhantomData};
    pub const VER_QUERY_VALUE_A: FunctionDef<unsafe extern "stdcall" fn(u32, u32, *const c_void, u32) -> bool> = FunctionDef{address: 0x0040dcfb, function_type: PhantomData};
    pub const ITOA: FunctionDef<unsafe extern "cdecl" fn(i32, *const i8, i32) -> *const i8> = FunctionDef{address: 0x0040ef4f, function_type: PhantomData};
    pub const SET_NEEDS_ORDER_RECALCULATE: FunctionDef<unsafe extern "stdcall" fn(u8)> = FunctionDef{address: 0x0040f15b, function_type: PhantomData};
    pub const SCALE_RECT: FunctionDef<unsafe extern "cdecl" fn(*const i32, i32, i32, i32, i32, i32, i32, i32) -> *const i32> = FunctionDef{address: 0x0040f33d, function_type: PhantomData};
    pub const EXPAND_RECT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, i32)> = FunctionDef{address: 0x0040f38d, function_type: PhantomData};
    pub const BFENTITY_TYPE_CAST_ZTANIMAL_TYPE: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> *const i32> = FunctionDef{address: 0x00410e20, function_type: PhantomData};
    pub const BFENTITY_TYPE_CAST_CONST_ZTFENCE_TYPE: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> *const i32> = FunctionDef{address: 0x00410e5c, function_type: PhantomData};
    pub const CLICK_ROTATE_CCW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00416cb7, function_type: PhantomData};
    pub const LISTABLE_OBJECT: FunctionDef<unsafe extern "cdecl" fn(i32, *const u32) -> u32> = FunctionDef{address: 0x004172e3, function_type: PhantomData};
    pub const NULLSUB_9: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00418d1e, function_type: PhantomData};
    pub const IME_UI_IGNORE_HOT_KEY: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> u32> = FunctionDef{address: 0x00418fdf, function_type: PhantomData};
    pub const NULL_STARTUP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004190ff, function_type: PhantomData};
    pub const UIRENDER_TEXT_0: FunctionDef<unsafe extern "cdecl" fn(u32, *const u8, i32, i32, i32, u32, i32, u32, u32, u32, u32, i8, i32)> = FunctionDef{address: 0x00419b0c, function_type: PhantomData};
    pub const UIRENDER_TEXT_1: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const u8, i32, i32, i32, u32, i32, u32, u32, u32, u32, i32, *const i32, u32, i32)> = FunctionDef{address: 0x00419c3d, function_type: PhantomData};
    pub const MAYBE_SNPRINTF: FunctionDef<unsafe extern "cdecl" fn(*const i8, i32, *const u8) -> u32> = FunctionDef{address: 0x0041b460, function_type: PhantomData};
    pub const LOAD_INI_VALUE_STRING: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32, *const u32) -> *const u32> = FunctionDef{address: 0x0041b4bc, function_type: PhantomData};
    pub const MAYBE_SSCANF: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u8, *const i32)> = FunctionDef{address: 0x0041b958, function_type: PhantomData};
    pub const SET_STATUS: FunctionDef<unsafe extern "cdecl" fn(i32, u32, i32, i32)> = FunctionDef{address: 0x0041d058, function_type: PhantomData};
    pub const NULLSUB_10: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0041e63a, function_type: PhantomData};
    pub const PICK_ATTRACTIVE_HABITAT: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, *const i32) -> *const i32> = FunctionDef{address: 0x00428917, function_type: PhantomData};
    pub const IME_UI_PROCESS_MESSAGE: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32, i32, *const u8) -> u32> = FunctionDef{address: 0x00441e13, function_type: PhantomData};
    pub const HIDE_LAYOUT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00443942, function_type: PhantomData};
    pub const SHOW_LAYOUT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00443960, function_type: PhantomData};
    pub const DIALOG_CALLBACK: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00443f0c, function_type: PhantomData};
    pub const BFENTITY_CAST_ZTKEEPER: FunctionDef<unsafe extern "cdecl" fn(i32) -> i32> = FunctionDef{address: 0x004460bc, function_type: PhantomData};
    pub const CRT_ISMBCGRAPH: FunctionDef<unsafe extern "cdecl" fn(u32) -> u32> = FunctionDef{address: 0x004491ea, function_type: PhantomData};
    pub const TILE_WITHIN_AVA: FunctionDef<unsafe extern "cdecl" fn(i32, i32) -> bool> = FunctionDef{address: 0x0044ed0c, function_type: PhantomData};
    pub const VALIDATE_NEIGHBOR_PATHS: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32)> = FunctionDef{address: 0x00451aa6, function_type: PhantomData};
    pub const CAN_PUT_PATH: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, i32) -> bool> = FunctionDef{address: 0x00451e44, function_type: PhantomData};
    pub const FCLOSE: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> u32> = FunctionDef{address: 0x00453334, function_type: PhantomData};
    pub const CHECK_CHARACTERISTICS_0: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> bool> = FunctionDef{address: 0x004537fe, function_type: PhantomData};
    pub const REFILL_ANIMAL_DISPLAY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0045390c, function_type: PhantomData};
    pub const CHECK_CHARACTERISTICS_1: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x00457d70, function_type: PhantomData};
    pub const MAKE_SHAPE_IDX: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32) -> u32> = FunctionDef{address: 0x0045e493, function_type: PhantomData};
    pub const D3DXMATRIX_ORTHO: FunctionDef<unsafe extern "stdcall" fn(*const f32, f32, f32, f32, f32)> = FunctionDef{address: 0x00462dd4, function_type: PhantomData};
    pub const D3DXVEC3CROSS: FunctionDef<unsafe extern "cdecl" fn(*const f32, *const f32, *const f32)> = FunctionDef{address: 0x00462eb2, function_type: PhantomData};
    pub const D3DXMATRIX_LOOK_AT: FunctionDef<unsafe extern "stdcall" fn(*const f32, *const f32, *const f32, *const f32)> = FunctionDef{address: 0x00462efe, function_type: PhantomData};
    pub const D3DXVEC3NORMALIZE: FunctionDef<unsafe extern "stdcall" fn(*const f32, *const f32)> = FunctionDef{address: 0x0046301a, function_type: PhantomData};
    pub const CREATE_ZTMEGATILE_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00463e1e, function_type: PhantomData};
    pub const CREATE_ZTHABITAT_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00464925, function_type: PhantomData};
    pub const CREATE_ZTTHOUGHT_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00464b34, function_type: PhantomData};
    pub const UPDATE_INFO_0: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x004673b5, function_type: PhantomData};
    pub const FILL_LIST_BOX_0: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x00467a33, function_type: PhantomData};
    pub const REFILL_HABITAT_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00467c6f, function_type: PhantomData};
    pub const REFILL_THOUGHTS_LIST: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x00467e76, function_type: PhantomData};
    pub const REFILL_ANIMAL_LIST: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x00467fc8, function_type: PhantomData};
    pub const SET_SELECTED_HABITAT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00468178, function_type: PhantomData};
    pub const CLICK_INFO_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004681d0, function_type: PhantomData};
    pub const HIDE_HABITAT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004682f1, function_type: PhantomData};
    pub const SHOW_HABITAT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0046836c, function_type: PhantomData};
    pub const UPDATE_ADMISSION: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00468865, function_type: PhantomData};
    pub const CLICK_TANK_MODIFY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00468c00, function_type: PhantomData};
    pub const CLICK_THOUGHTS_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0046981e, function_type: PhantomData};
    pub const CLICK_DONATIONS_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004699d2, function_type: PhantomData};
    pub const CLICK_ANIMALS_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00469af2, function_type: PhantomData};
    pub const REFILL_STAFF_DISPLAY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00469e10, function_type: PhantomData};
    pub const FILL_LIST_BOX_1: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0046a040, function_type: PhantomData};
    pub const UPDATE_INFO_1: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x0046a144, function_type: PhantomData};
    pub const SHOW_GUEST_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0046a91b, function_type: PhantomData};
    pub const CLICK_GRAB_ANIMAL: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0046af10, function_type: PhantomData};
    pub const SET_CURSOR_QUALITY: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x0046bb82, function_type: PhantomData};
    pub const CHANGE_FUNDING: FunctionDef<unsafe extern "cdecl" fn(i32, u8, u32, u32, u32, u32)> = FunctionDef{address: 0x0046c2b9, function_type: PhantomData};
    pub const CLICK_CONSERVATION: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00470a71, function_type: PhantomData};
    pub const CLICK_RESEARCH: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0047104b, function_type: PhantomData};
    pub const UPDATE_INFO_2: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0047108a, function_type: PhantomData};
    pub const CLICK_STAFF_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004720cc, function_type: PhantomData};
    pub const ADD_SPECIES_FROM_HABITAT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const i32)> = FunctionDef{address: 0x0047375c, function_type: PhantomData};
    pub const COLLECT_ANIMAL_TYPES: FunctionDef<unsafe extern "stdcall" fn() -> *const i32> = FunctionDef{address: 0x00473978, function_type: PhantomData};
    pub const UPDATE_EXHIBIT_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00473b1f, function_type: PhantomData};
    pub const UPDATE_STATS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00473b61, function_type: PhantomData};
    pub const SHOW_LIST_SELECT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00474350, function_type: PhantomData};
    pub const AVAIL_LIST_SELECT: FunctionDef<unsafe extern "stdcall" fn(i32)> = FunctionDef{address: 0x004743cf, function_type: PhantomData};
    pub const ENABLE_EVERYTHING: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004745a7, function_type: PhantomData};
    pub const SHOW_SHOW_SETUP_PANEL: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x004746a2, function_type: PhantomData};
    pub const SHOW_SHOW_PANEL: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00474771, function_type: PhantomData};
    pub const INCREASE_ADMISSION: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004758aa, function_type: PhantomData};
    pub const ADD_TRICK: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x0047594f, function_type: PhantomData};
    pub const COPY_LIST_TO_SCRIPT: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00475d92, function_type: PhantomData};
    pub const CLICK_SAVE_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00477004, function_type: PhantomData};
    pub const CLICK_SAVE_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00477041, function_type: PhantomData};
    pub const GET_SAVE_FILE_NAME_A: FunctionDef<unsafe extern "stdcall" fn(u32) -> bool> = FunctionDef{address: 0x00477046, function_type: PhantomData};
    pub const WRITE_BYTES_TO_FILE: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32, u32, *const i8) -> i32> = FunctionDef{address: 0x0047772e, function_type: PhantomData};
    pub const PLAY_SHOW_END_SOUND: FunctionDef<unsafe extern "cdecl" fn(*const u32, u16, i32, u32)> = FunctionDef{address: 0x0047b0d4, function_type: PhantomData};
    pub const FORCE_RESEARCH: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0047ebd4, function_type: PhantomData};
    pub const HIDE_INFO_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0047ecc0, function_type: PhantomData};
    pub const HIDE_DEVELOPER: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0047ed35, function_type: PhantomData};
    pub const HIDE_INFO_LABELS_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0047ed53, function_type: PhantomData};
    pub const DEPOPULATE_OBJ_LIST_0: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x0047edc8, function_type: PhantomData};
    pub const HIDE_DEVELOPER_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0047ee2b, function_type: PhantomData};
    pub const SHOW_DEVELOPER: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0047ee5d, function_type: PhantomData};
    pub const CLICK_DEVELOPER_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0047ee74, function_type: PhantomData};
    pub const REPOPULATE_OBJ_LIST_0: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const u8)> = FunctionDef{address: 0x0047ee98, function_type: PhantomData};
    pub const SHOW_DEVELOPER_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0047f0a2, function_type: PhantomData};
    pub const CHECK_KEEPER_INFO_BUTTON: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004830c0, function_type: PhantomData};
    pub const UNCLICK_KEEPER_INFO: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x0048330d, function_type: PhantomData};
    pub const CLICK_INFO_PLAQUE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004833e3, function_type: PhantomData};
    pub const SET_MAIN_TEXT: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x00483481, function_type: PhantomData};
    pub const SHOW_GENERAL_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004834b5, function_type: PhantomData};
    pub const UPDATE_INFO_3: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004834cc, function_type: PhantomData};
    pub const UPDATE_INFO_4: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00483724, function_type: PhantomData};
    pub const CLICK_KEEPER_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00483b21, function_type: PhantomData};
    pub const CLICK_TOPIC_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x0048482b, function_type: PhantomData};
    pub const CLICK_ABOUT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00484b9a, function_type: PhantomData};
    pub const HIDE_CBUILDING_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004881a9, function_type: PhantomData};
    pub const UPDATE_INFO_5: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00488446, function_type: PhantomData};
    pub const SHOW_CBUILDING_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00488b79, function_type: PhantomData};
    pub const S_SET_KEY: FunctionDef<unsafe extern "cdecl" fn(*const c_void, i32)> = FunctionDef{address: 0x0048a80a, function_type: PhantomData};
    pub const CLICK_ANIMAL_INFO_FOLLOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0048c7ef, function_type: PhantomData};
    pub const CLICK_SELL_ENTITY: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x0048d0b4, function_type: PhantomData};
    pub const CLICK_ROTATE_RIGHT_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0048e40f, function_type: PhantomData};
    pub const FIND_BEST_RATING: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32, bool) -> *const i32> = FunctionDef{address: 0x00498a05, function_type: PhantomData};
    pub const UPDATE_INFO_6: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x004a02f7, function_type: PhantomData};
    pub const HIDE_RES_CON: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004a02fc, function_type: PhantomData};
    pub const SHOW_RES_CON: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004a031a, function_type: PhantomData};
    pub const CLICK_MESSAGES: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004a0399, function_type: PhantomData};
    pub const PERSISTENT_TEXT_CALLBACK: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004a09f8, function_type: PhantomData};
    pub const NULLSUB_11: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004aba22, function_type: PhantomData};
    pub const NULLSUB_12: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004abafb, function_type: PhantomData};
    pub const NULLSUB_13: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004abc9b, function_type: PhantomData};
    pub const NULLSUB_14: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ac022, function_type: PhantomData};
    pub const NULLSUB_15: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ac06c, function_type: PhantomData};
    pub const SET_NEIGHBOR: FunctionDef<unsafe extern "cdecl" fn(u32, *const u8, u32, i32, *const c_void, i32, u32)> = FunctionDef{address: 0x004ac3f9, function_type: PhantomData};
    pub const NULLSUB_16: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ad05f, function_type: PhantomData};
    pub const CLICK_ROTATE_CW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b071a, function_type: PhantomData};
    pub const CLICK_ZOOM_OUT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b0779, function_type: PhantomData};
    pub const CLICK_ZOOM_IN: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b081b, function_type: PhantomData};
    pub const FPS: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x004b1949, function_type: PhantomData};
    pub const SAVE_INI_VALUE_STRING: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *const u32)> = FunctionDef{address: 0x004b294a, function_type: PhantomData};
    pub const NULLSUB_17: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004b31cf, function_type: PhantomData};
    pub const ATOF: FunctionDef<unsafe extern "thiscall" fn(*const c_void, *const f32, *const u32) -> *const f32> = FunctionDef{address: 0x004b40ae, function_type: PhantomData};
    pub const TIME: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> i32> = FunctionDef{address: 0x004bc0c7, function_type: PhantomData};
    pub const GET_OLD_DATE: FunctionDef<unsafe extern "stdcall" fn() -> i64> = FunctionDef{address: 0x004c2bb9, function_type: PhantomData};
    pub const FOPEN: FunctionDef<unsafe extern "cdecl" fn(u32, *const i8) -> *const u32> = FunctionDef{address: 0x004c641b, function_type: PhantomData};
    pub const NULLSUB_18: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c6761, function_type: PhantomData};
    pub const NULLSUB_19: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c67d5, function_type: PhantomData};
    pub const CLEAR_STATS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004c6f95, function_type: PhantomData};
    pub const CLICK_GO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ca34e, function_type: PhantomData};
    pub const CLICK_MAP_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ca58e, function_type: PhantomData};
    pub const S_GET_KEY: FunctionDef<unsafe extern "cdecl" fn(*const c_void) -> i32> = FunctionDef{address: 0x004cab6a, function_type: PhantomData};
    pub const FILL_SCENARIO_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cacf3, function_type: PhantomData};
    pub const S_IS_COMPLETED: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> u32> = FunctionDef{address: 0x004cae52, function_type: PhantomData};
    pub const SHOW_SCENARIO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004caf09, function_type: PhantomData};
    pub const SET_CASH: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004cb384, function_type: PhantomData};
    pub const SHOW_MAP_SELECT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cb4b1, function_type: PhantomData};
    pub const MAKE_INITIAL_DIR: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> u32> = FunctionDef{address: 0x004cb6b6, function_type: PhantomData};
    pub const CLICK_SAVE_AS_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cb8ed, function_type: PhantomData};
    pub const CLICK_SAVE_AS_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cb9b4, function_type: PhantomData};
    pub const IMM_GET_DEFAULT_IMEWND: FunctionDef<unsafe extern "stdcall" fn(u32) -> u32> = FunctionDef{address: 0x004cc6cb, function_type: PhantomData};
    pub const MAKE_FILE_FILTER: FunctionDef<unsafe extern "cdecl" fn(*const u8)> = FunctionDef{address: 0x004cc6eb, function_type: PhantomData};
    pub const GET_OPEN_FILE_NAME_A: FunctionDef<unsafe extern "stdcall" fn(u32) -> bool> = FunctionDef{address: 0x004cc7cb, function_type: PhantomData};
    pub const CLICK_LOAD_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004cc7d1, function_type: PhantomData};
    pub const COMMIT_IF_POSSIBLE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004da2e0, function_type: PhantomData};
    pub const SHOW_TERRAFORM_LAYOUT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004da60d, function_type: PhantomData};
    pub const CONVERT_TERRAIN_TYPE_VECTOR: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> *const i32> = FunctionDef{address: 0x004da780, function_type: PhantomData};
    pub const CLICK_BUY_HABITAT_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i8)> = FunctionDef{address: 0x004da916, function_type: PhantomData};
    pub const SHOW_INFO_0: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x004dab14, function_type: PhantomData};
    pub const REPOPULATE_OBJ_LIST_1: FunctionDef<unsafe extern "cdecl" fn(*const i32, *const u8)> = FunctionDef{address: 0x004dae5c, function_type: PhantomData};
    pub const SHOW_FENCE_BUTTONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004db63c, function_type: PhantomData};
    pub const CLICK_PAINT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004dcb50, function_type: PhantomData};
    pub const CLICK_MODIFY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004dd68c, function_type: PhantomData};
    pub const CLICK_UNDO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004de9ce, function_type: PhantomData};
    pub const HIDE_EXPANSION_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e0ee9, function_type: PhantomData};
    pub const HIDE_INFO_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e0f12, function_type: PhantomData};
    pub const UNCLICK_BUY_HABITAT_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e0fe6, function_type: PhantomData};
    pub const DEPOPULATE_OBJ_LIST_1: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x004e1006, function_type: PhantomData};
    pub const HIDE_BUY_HABITAT_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e1079, function_type: PhantomData};
    pub const DESELECTED_TAB_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e1088, function_type: PhantomData};
    pub const RECORD_SCROLL_POS_0: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004e27a9, function_type: PhantomData};
    pub const SHOW_INFO_PLAQUE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e2865, function_type: PhantomData};
    pub const HIDE_INFO_LABELS_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e28c8, function_type: PhantomData};
    pub const HIDE_INFO_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e2967, function_type: PhantomData};
    pub const HIDE_BUY_ANIMAL_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e2ba6, function_type: PhantomData};
    pub const UNCLICK_BUY_ANIMAL_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e2bb5, function_type: PhantomData};
    pub const SHOW_BUY_ANIMAL_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e2bda, function_type: PhantomData};
    pub const DEPOPULATE_OBJ_LIST_2: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x004e2bec, function_type: PhantomData};
    pub const HIDE_BUY_ANIMAL: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e2cdd, function_type: PhantomData};
    pub const CLICK_BUY_ANIMAL_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i8)> = FunctionDef{address: 0x004e2cf8, function_type: PhantomData};
    pub const SHOW_INFO_1: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x004e2f17, function_type: PhantomData};
    pub const SHOW_INFO_LABELS_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e32c6, function_type: PhantomData};
    pub const REPOPULATE_OBJ_LIST_2: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004e334b, function_type: PhantomData};
    pub const SET_SUBTITLE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004e3842, function_type: PhantomData};
    pub const DESELECTED_TAB_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3867, function_type: PhantomData};
    pub const SHOW_BUY_ANIMAL: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3917, function_type: PhantomData};
    pub const CLICK_ANIMAL_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3bc1, function_type: PhantomData};
    pub const HIDE_ROTATE_BUTTONS_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3c83, function_type: PhantomData};
    pub const SHOW_SEX_BUTTONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3d22, function_type: PhantomData};
    pub const CLICK_SEX_BUTTON: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3ec3, function_type: PhantomData};
    pub const HIDE_INFO_3: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3f64, function_type: PhantomData};
    pub const HIDE_INFO_LABELS_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e3fd9, function_type: PhantomData};
    pub const HIDE_BUY_OBJ_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e4012, function_type: PhantomData};
    pub const DEPOPULATE_OBJ_LIST_3: FunctionDef<unsafe extern "cdecl" fn(i8)> = FunctionDef{address: 0x004e4021, function_type: PhantomData};
    pub const UNCLICK_BUY_OBJECT_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e4084, function_type: PhantomData};
    pub const HIDE_BUY_OBJECT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e40d9, function_type: PhantomData};
    pub const CLICK_BUY_OBJECT_LIST: FunctionDef<unsafe extern "cdecl" fn(*const i8)> = FunctionDef{address: 0x004e40f4, function_type: PhantomData};
    pub const REPOPULATE_OBJ_LIST_3: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004e4343, function_type: PhantomData};
    pub const SET_GROUPING_TITLE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004e4890, function_type: PhantomData};
    pub const DESELECTED_TAB_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e48b5, function_type: PhantomData};
    pub const SHOW_BUY_OBJ_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e48be, function_type: PhantomData};
    pub const CLICK_BUILDING_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e4951, function_type: PhantomData};
    pub const SHOW_BUY_OBJECT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e49f5, function_type: PhantomData};
    pub const SELECT_EXPANSION: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e4c4d, function_type: PhantomData};
    pub const SHOW_EXPANSION_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e4c97, function_type: PhantomData};
    pub const CLICK_SCENERY_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e5090, function_type: PhantomData};
    pub const CLICK_ROTATE_RIGHT_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e5134, function_type: PhantomData};
    pub const RECORD_SCROLL_POS_1: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x004e5835, function_type: PhantomData};
    pub const SHOW_ROTATE_BUTTONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e58f9, function_type: PhantomData};
    pub const CLICK_SHELTERS_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e60e8, function_type: PhantomData};
    pub const CLICK_TOYS_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e6366, function_type: PhantomData};
    pub const CLICK_SHOW_TOYS_TAB: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e6414, function_type: PhantomData};
    pub const HIDE_ROTATE_BUTTONS_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e65ab, function_type: PhantomData};
    pub const UNCLICK_HIRE_STAFF_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e6711, function_type: PhantomData};
    pub const DEPOPULATE_OBJ_LIST_4: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e673b, function_type: PhantomData};
    pub const HIDE_HIRE_STAFF_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e6794, function_type: PhantomData};
    pub const CLICK_HIRE_STAFF_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004e69b8, function_type: PhantomData};
    pub const SHOW_INFO_2: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x004e6ad3, function_type: PhantomData};
    pub const SHOW_INFO_LABELS_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e6b43, function_type: PhantomData};
    pub const REPOPULATE_OBJ_LIST_4: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004e6bbd, function_type: PhantomData};
    pub const STAFF_COMPARE: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> bool> = FunctionDef{address: 0x004e6fd6, function_type: PhantomData};
    pub const SET_TEXT: FunctionDef<unsafe extern "cdecl" fn(u32, *const u32)> = FunctionDef{address: 0x004eae2f, function_type: PhantomData};
    pub const UPDATE_INFO_7: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x004eae69, function_type: PhantomData};
    pub const UPDATE_INFO_TAIL_0X4EAF2E: FunctionDef<unsafe extern "cdecl" fn(*const i16, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u32, u32, u32, u32)> = FunctionDef{address: 0x004eaf2e, function_type: PhantomData};
    pub const SET_TIME: FunctionDef<unsafe extern "cdecl" fn(u16, i32, f32)> = FunctionDef{address: 0x004eb0a8, function_type: PhantomData};
    pub const SET_IMAGE: FunctionDef<unsafe extern "cdecl" fn(u16, *const i8)> = FunctionDef{address: 0x004eb173, function_type: PhantomData};
    pub const SET_TOOLTIP: FunctionDef<unsafe extern "cdecl" fn(u16, *const u32)> = FunctionDef{address: 0x004eb19a, function_type: PhantomData};
    pub const GET_BRANCH: FunctionDef<unsafe extern "stdcall" fn() -> *const i16> = FunctionDef{address: 0x004eb21b, function_type: PhantomData};
    pub const FILL_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004eb270, function_type: PhantomData};
    pub const REFILLL_ANIMAL_DISPLAY: FunctionDef<unsafe extern "cdecl" fn(u8, u8, u8, u32, u32, u32)> = FunctionDef{address: 0x004ed7f1, function_type: PhantomData};
    pub const CLICK_ANIMAL_INFO_CLOSE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ed80a, function_type: PhantomData};
    pub const SHOW_ANIMAL_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004ee665, function_type: PhantomData};
    pub const CLICK_TAB: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x004ee81b, function_type: PhantomData};
    pub const SHOW_SCENARIO_OBJECTIVES: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004efdf6, function_type: PhantomData};
    pub const UPDATE_SCENARIO_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f004a, function_type: PhantomData};
    pub const CHECK_TRIGGER_ELE: FunctionDef<unsafe extern "cdecl" fn(i32) -> bool> = FunctionDef{address: 0x004f052c, function_type: PhantomData};
    pub const UPDATE_MULTI_BUILDING_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f0979, function_type: PhantomData};
    pub const SET_BUILDING_SORT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x004f09ad, function_type: PhantomData};
    pub const SET_TERRAFORMING: FunctionDef<unsafe extern "cdecl" fn(*const bool, i32)> = FunctionDef{address: 0x004f1e6e, function_type: PhantomData};
    pub const UPDATE_PROGRESS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f202e, function_type: PhantomData};
    pub const IME_UI_FINALIZE_STRING: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x004f2976, function_type: PhantomData};
    pub const CHECK_EDGE_VISIBILITY_BLOCKER: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, i32) -> bool> = FunctionDef{address: 0x004f2fa0, function_type: PhantomData};
    pub const CHECK_FENCE_VISIBILITY: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, i32) -> bool> = FunctionDef{address: 0x004f2fcf, function_type: PhantomData};
    pub const LOS: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32) -> u32> = FunctionDef{address: 0x004f39a2, function_type: PhantomData};
    pub const CHECK_CHARACTERISTICS_2: FunctionDef<unsafe extern "cdecl" fn(i32) -> bool> = FunctionDef{address: 0x004f5d7f, function_type: PhantomData};
    pub const ELEM20_DESTROY_FLAG_0X500EB1: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u8) -> u32> = FunctionDef{address: 0x00500eb1, function_type: PhantomData};
    pub const NULLSUB_20: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00501634, function_type: PhantomData};
    pub const CLICK_NEW_0: FunctionDef<unsafe extern "cdecl" fn(i8) -> u32> = FunctionDef{address: 0x00501699, function_type: PhantomData};
    pub const CLICK_NEW_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00501713, function_type: PhantomData};
    pub const CLICK_LOAD_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00501d71, function_type: PhantomData};
    pub const CLICK_LOAD_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00501df6, function_type: PhantomData};
    pub const NULLSUB_21: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00503e72, function_type: PhantomData};
    pub const NULLSUB_22: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00503ebc, function_type: PhantomData};
    pub const NULLSUB_23: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00504060, function_type: PhantomData};
    pub const NULLSUB_24: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005040aa, function_type: PhantomData};
    pub const NULLSUB_25: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005041d6, function_type: PhantomData};
    pub const NULLSUB_26: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00504220, function_type: PhantomData};
    pub const CLICK_BULLDOZER: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00509722, function_type: PhantomData};
    pub const UNCLICK_BULLDOZER: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005097b8, function_type: PhantomData};
    pub const CHECK_LAST_FILE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0050ef37, function_type: PhantomData};
    pub const SHOW_STARTUP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0050f1c8, function_type: PhantomData};
    pub const SET_SELECTED_MAP: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0050f396, function_type: PhantomData};
    pub const SET_DOWNLOAD_STATE_0: FunctionDef<unsafe extern "cdecl" fn(i32, i8)> = FunctionDef{address: 0x00512970, function_type: PhantomData};
    pub const SET_DOWNLOAD_STATE_1: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00512c87, function_type: PhantomData};
    pub const FIND_MAPS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00512c97, function_type: PhantomData};
    pub const TOPIC_COMPARE: FunctionDef<unsafe extern "cdecl" fn(*const u8, *const u8, *const i8, *const i8) -> bool> = FunctionDef{address: 0x00513d56, function_type: PhantomData};
    pub const CLEAR_Q23STD539_TREE_Q23STD90PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_13SUPERKEEPER_T_Q33STD289MAP_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_13SUPERKEEPER_T_Q23STD73LESS_Q23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_Q23STD109ALLOCATOR_Q23STD90PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_13SUPERKEEPER_T13VALUE_COMPARE_Q23STD109ALLOCATOR_Q23STD90PAIR_CQ23STD59BASIC_STRINGC_Q23STD14CHAR_TRAITSC_Q23STD12ALLOCATORC_13SUPERKEEPER_T_FV: FunctionDef<unsafe extern "thiscall" fn(*const c_void)> = FunctionDef{address: 0x005145cc, function_type: PhantomData};
    pub const PARSE_CONFIG: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00514b27, function_type: PhantomData};
    pub const CHECK_TERRAIN_OPTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00517854, function_type: PhantomData};
    pub const SAVE_TERRAIN_OPTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005178d7, function_type: PhantomData};
    pub const ADJUST_TERRAIN: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00517b9a, function_type: PhantomData};
    pub const ENUMERATE_DISPLAY_MODES: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00518cbb, function_type: PhantomData};
    pub const INIT_TERRAIN_OPTIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00518d7f, function_type: PhantomData};
    pub const ADJUST_TOOLTIP_DURATION: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0051a59f, function_type: PhantomData};
    pub const CREATE_ZTSCRIPT_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0051e0d6, function_type: PhantomData};
    pub const CREATE_ZTRESEARCH_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0051e293, function_type: PhantomData};
    pub const CREATE_ZTSHOW_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x0051f79e, function_type: PhantomData};
    pub const CREATE_ZTMESSAGE_QUEUE: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00520b61, function_type: PhantomData};
    pub const CREATE_ZTMINI_MAP: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00520d1c, function_type: PhantomData};
    pub const LOAD_INI_VALUE_FLOAT: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, f32) -> f32> = FunctionDef{address: 0x0052211d, function_type: PhantomData};
    pub const CREATE_ALPHA_SURFACE: FunctionDef<unsafe extern "cdecl" fn(*const i32, u32, *const u32) -> bool> = FunctionDef{address: 0x00522a31, function_type: PhantomData};
    pub const LOAD_IMAGE: FunctionDef<unsafe extern "stdcall" fn(*const i8)> = FunctionDef{address: 0x005232ad, function_type: PhantomData};
    pub const LOAD_IMAGE_TAIL_0X52330A: FunctionDef<unsafe extern "stdcall" fn(u8, u8, u8)> = FunctionDef{address: 0x0052330a, function_type: PhantomData};
    pub const LOAD_IMAGE_TAIL_0X523326: FunctionDef<unsafe extern "cdecl" fn(u8, u8, u8, u8, u32, u8, u8, u8, u8, u8, u32)> = FunctionDef{address: 0x00523326, function_type: PhantomData};
    pub const LOAD_IMAGE_TAIL_0X523482: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00523482, function_type: PhantomData};
    pub const CREATE_ZTMARKETING_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x005257e7, function_type: PhantomData};
    pub const CREATE_ZTSCENARIO_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00525e27, function_type: PhantomData};
    pub const DSCREATE8: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> u32> = FunctionDef{address: 0x0052770b, function_type: PhantomData};
    pub const INFLATE_BLOCKS_NEW: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32) -> *const i32> = FunctionDef{address: 0x0052786a, function_type: PhantomData};
    pub const INFLATE_INIT2: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const i8, i32) -> u32> = FunctionDef{address: 0x005278e5, function_type: PhantomData};
    pub const CREATE_ZTGAME_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x00527dc7, function_type: PhantomData};
    pub const CREATE_DXSND_MGR: FunctionDef<unsafe extern "stdcall" fn() -> *const u32> = FunctionDef{address: 0x005280c3, function_type: PhantomData};
    pub const DIR_SEARCH: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> *const u32> = FunctionDef{address: 0x00529b75, function_type: PhantomData};
    pub const SETUP_PROGRESS_BAR: FunctionDef<unsafe extern "cdecl" fn(i32, i32)> = FunctionDef{address: 0x0052ae16, function_type: PhantomData};
    pub const SPLIT_PATH: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const i32) -> *const u32> = FunctionDef{address: 0x0052b6d0, function_type: PhantomData};
    pub const GET_LOG_LEVEL_STRING: FunctionDef<unsafe extern "cdecl" fn(u32) -> *const i8> = FunctionDef{address: 0x0052ba65, function_type: PhantomData};
    pub const UPDATE_MARKETING_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0052f686, function_type: PhantomData};
    pub const UPDATE_FINANCE_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0052fa39, function_type: PhantomData};
    pub const UPDATE_RATINGS_GRAPH: FunctionDef<unsafe extern "cdecl" fn(*const c_void)> = FunctionDef{address: 0x0052feef, function_type: PhantomData};
    pub const UPDATE_GRAPHS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0052ff4d, function_type: PhantomData};
    pub const UPDATE_ZOO_STATUS_INFO: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0053002b, function_type: PhantomData};
    pub const UPDATE_DONATIONS_GRAPH: FunctionDef<unsafe extern "cdecl" fn(*const c_void)> = FunctionDef{address: 0x00530a0e, function_type: PhantomData};
    pub const UPDATE_PROFIT_GRAPH: FunctionDef<unsafe extern "cdecl" fn(*const c_void)> = FunctionDef{address: 0x00530aff, function_type: PhantomData};
    pub const UPDATE_ATTENDANCE_GRAPH: FunctionDef<unsafe extern "cdecl" fn(*const c_void)> = FunctionDef{address: 0x00530bf2, function_type: PhantomData};
    pub const SHOW_ZOO_STATUS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005314f3, function_type: PhantomData};
    pub const SHOW_AWARDS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0053167f, function_type: PhantomData};
    pub const CLICK_SNAPSHOT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00532df9, function_type: PhantomData};
    pub const IJL_INIT_0: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x00532f9b, function_type: PhantomData};
    pub const IJL_WRITE: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x00533041, function_type: PhantomData};
    pub const IJL_FREE_0: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x00533047, function_type: PhantomData};
    pub const IJL_INIT_1: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x0053304d, function_type: PhantomData};
    pub const IJL_FREE_1: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x005330ae, function_type: PhantomData};
    pub const IJL_INIT_2: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x005330b4, function_type: PhantomData};
    pub const NULLSUB_27: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005330ba, function_type: PhantomData};
    pub const IJL_INIT_3: FunctionDef<unsafe extern "cdecl" fn()> = FunctionDef{address: 0x00533180, function_type: PhantomData};
    pub const INIT_VIDEO_QUALITY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00533a78, function_type: PhantomData};
    pub const INIT_IME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00534288, function_type: PhantomData};
    pub const IME_UI_UPDATE_COLOR_ALPHA: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0053445c, function_type: PhantomData};
    pub const IME_UI_SET_APPEARANCE: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x005344b5, function_type: PhantomData};
    pub const LOAD_STRING_AS_UINT: FunctionDef<unsafe extern "cdecl" fn(u32) -> u32> = FunctionDef{address: 0x00534744, function_type: PhantomData};
    pub const INIT_IMEAPPEARANCE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00534767, function_type: PhantomData};
    pub const LOAD_STRING_TO_GLOBAL_BUFFER: FunctionDef<unsafe extern "cdecl" fn(u32) -> *const u8> = FunctionDef{address: 0x005349b0, function_type: PhantomData};
    pub const IME_UI_INITIALIZE: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x00534a7c, function_type: PhantomData};
    pub const IME_UI_SET_SUPPORT_LEVEL: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x005350d9, function_type: PhantomData};
    pub const IME_UI_CHECK_TOGGLE_STATE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00535119, function_type: PhantomData};
    pub const GET_FILE_VERSION_INFO_SIZE_A: FunctionDef<unsafe extern "stdcall" fn(u32, u32) -> u32> = FunctionDef{address: 0x005357d6, function_type: PhantomData};
    pub const GET_FILE_VERSION_INFO_A: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32) -> bool> = FunctionDef{address: 0x005357dc, function_type: PhantomData};
    pub const INIT_IME_UI_CALLBACKS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005357e2, function_type: PhantomData};
    pub const INIT_TERRAIN_QUALITY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00536599, function_type: PhantomData};
    pub const INIT_SOUND_QUALITY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0053672f, function_type: PhantomData};
    pub const GET_DXVERSION: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00536bce, function_type: PhantomData};
    pub const CALL_EBUEULA: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32, *const u32) -> u32> = FunctionDef{address: 0x00536de0, function_type: PhantomData};
    pub const CHECK_CD: FunctionDef<unsafe extern "stdcall" fn() -> u8> = FunctionDef{address: 0x00536ffb, function_type: PhantomData};
    pub const GET_CDPATH: FunctionDef<unsafe extern "cdecl" fn(u8, u32) -> u32> = FunctionDef{address: 0x005370bc, function_type: PhantomData};
    pub const CHECK_INSTALLED_EXPANSIONS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005371b3, function_type: PhantomData};
    pub const LOCALTIME: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> *const i32> = FunctionDef{address: 0x0053833a, function_type: PhantomData};
    pub const CREATE_BFFONT_CACHE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005389b9, function_type: PhantomData};
    pub const INIT_TANKFILTER_CLASS_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00550afe, function_type: PhantomData};
    pub const INIT_RUBBLE_CLASS_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0056185e, function_type: PhantomData};
    pub const INIT_FOOD_CLASS_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00563dfb, function_type: PhantomData};
    pub const INIT_TANKWALL_CLASS_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00575dc5, function_type: PhantomData};
    pub const SINIT_ZT_CPP_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005784d3, function_type: PhantomData};
    pub const SINIT_ZT_CPP_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00579322, function_type: PhantomData};
    pub const LOAD_INI_DEBUG_SETTINGS: FunctionDef<unsafe extern "stdcall" fn() -> u32> = FunctionDef{address: 0x00579f4c, function_type: PhantomData};
    pub const INITIALIZE_APPLICATION_HEAP: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x0057becf, function_type: PhantomData};
    pub const SINIT_ZOO_TYCOON_APP_CP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0057c528, function_type: PhantomData};
    pub const EXIT: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0057e4b7, function_type: PhantomData};
    pub const INIT_GLOBAL_BFREGISTRY: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005886cd, function_type: PhantomData};
    pub const HIDE_SHOW_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0058990a, function_type: PhantomData};
    pub const CHANGE_MARKETING_FUNDING: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00589a3e, function_type: PhantomData};
    pub const SHOW_SHOW_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00589b34, function_type: PhantomData};
    pub const HIDE_SHOW_PANEL: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00589b53, function_type: PhantomData};
    pub const CLICK_ROTATE_LEFT_0: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00589cf4, function_type: PhantomData};
    pub const SET_TOGGLE_ENTITY_TOOLTIPS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0058b67d, function_type: PhantomData};
    pub const ADJUST_VOLUME: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0058b98d, function_type: PhantomData};
    pub const CLICK_SCENARIO_LIST: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x0058e9bb, function_type: PhantomData};
    pub const S_IS_UNLOCKED: FunctionDef<unsafe extern "cdecl" fn(*const i32) -> u32> = FunctionDef{address: 0x0058eafa, function_type: PhantomData};
    pub const SET_AVAIL: FunctionDef<unsafe extern "cdecl" fn(i32, u32)> = FunctionDef{address: 0x0058fd9f, function_type: PhantomData};
    pub const SET_BUILDING_UPGRADE: FunctionDef<unsafe extern "cdecl" fn(i32, i32, *const i8, i32, i32, i32, i8) -> bool> = FunctionDef{address: 0x0058feb7, function_type: PhantomData};
    pub const HIDE_STARTUP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0059274c, function_type: PhantomData};
    pub const IS_ZOO_WALL: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> bool> = FunctionDef{address: 0x005947b2, function_type: PhantomData};
    pub const IS_ZOO_GATE: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> bool> = FunctionDef{address: 0x0059486c, function_type: PhantomData};
    pub const CLICK_HABITAT_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00599ae7, function_type: PhantomData};
    pub const CLICK_GUEST_INFO_CLOSE: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00599c18, function_type: PhantomData};
    pub const FIX_FENCE_ON_TILE: FunctionDef<unsafe extern "cdecl" fn(*const u32, u32)> = FunctionDef{address: 0x0059a4a4, function_type: PhantomData};
    pub const SET_FAMILY_CHARACTERISTIC: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x0059abd5, function_type: PhantomData};
    pub const SET_FOOD_CHARACTERISTIC: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x0059addb, function_type: PhantomData};
    pub const SET_ENTITY_CHARACTERISTIC: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x0059af88, function_type: PhantomData};
    pub const SET_TRICK_AVAILABLE: FunctionDef<unsafe extern "cdecl" fn(i32, u32) -> bool> = FunctionDef{address: 0x0059b60a, function_type: PhantomData};
    pub const SET_EFFECT_DISCOUNT: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x0059b6b5, function_type: PhantomData};
    pub const CLICK_PAUSE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0059c7a4, function_type: PhantomData};
    pub const VIEW_NEARBY_EXHIBIT: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x005a0706, function_type: PhantomData};
    pub const HABITAT_FACING: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> *const c_void> = FunctionDef{address: 0x005a0774, function_type: PhantomData};
    pub const HANDLE_ELE_DISABLE: FunctionDef<unsafe extern "cdecl" fn(*const i32)> = FunctionDef{address: 0x005a0ec8, function_type: PhantomData};
    pub const INIT_SHOW_SCRIPT_STATE: FunctionDef<unsafe extern "stdcall" fn() -> i32> = FunctionDef{address: 0x005a3de4, function_type: PhantomData};
    pub const FLYINGOBJECT: FunctionDef<unsafe extern "cdecl" fn(u32) -> *const i32> = FunctionDef{address: 0x005a58ff, function_type: PhantomData};
    pub const PLAY_TRICK_SOUND: FunctionDef<unsafe extern "cdecl" fn(*const u32, u16, i32)> = FunctionDef{address: 0x005a7601, function_type: PhantomData};
    pub const NULLSUB_28: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005aacaf, function_type: PhantomData};
    pub const SET_FULLSCREEN: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005ac651, function_type: PhantomData};
    pub const SET_WINDOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005aff13, function_type: PhantomData};
    pub const HIDE_MAP_SELECT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b0f12, function_type: PhantomData};
    pub const ZTSCENARIO_MGR_TRIGGER: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x005b0f51, function_type: PhantomData};
    pub const UPDATE_INFO_8: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b108b, function_type: PhantomData};
    pub const CHECK_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x005b10f4, function_type: PhantomData};
    pub const CLICK_STAFF_LIST_TAIL_0X5B6723: FunctionDef<unsafe extern "cdecl" fn(*const u32)> = FunctionDef{address: 0x005b6723, function_type: PhantomData};
    pub const FAST_ERROR_EXIT: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x005fcf1c, function_type: PhantomData};
    pub const CRT_FATAL_ERROR_NOTIFY: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x005fd10e, function_type: PhantomData};
    pub const RTL_UNWIND: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32)> = FunctionDef{address: 0x005fd361, function_type: PhantomData};
    pub const LP_TOP_LEVEL_EXCEPTION_FILTER_005FD602: FunctionDef<unsafe extern "stdcall" fn(*const i32) -> u32> = FunctionDef{address: 0x005fd602, function_type: PhantomData};
    pub const ENTITY_TYPE_COMPARE: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const c_void) -> bool> = FunctionDef{address: 0x005fea92, function_type: PhantomData};
    pub const RESEARCH_CAT: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00607001, function_type: PhantomData};
    pub const FIX_ALL_FENCES: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006070ef, function_type: PhantomData};
    pub const GEORGE_W: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00607174, function_type: PhantomData};
    pub const SET_ALL_BUILDING_COLORS: FunctionDef<unsafe extern "cdecl" fn(u8, u8)> = FunctionDef{address: 0x006072e4, function_type: PhantomData};
    pub const SET_ALL_GUEST_COLORS: FunctionDef<unsafe extern "cdecl" fn(u8, u8, u8)> = FunctionDef{address: 0x0060739a, function_type: PhantomData};
    pub const COLLOSEUM: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006074ed, function_type: PhantomData};
    pub const HITCHCOCK: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00607552, function_type: PhantomData};
    pub const DEER_BEAR: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006075ea, function_type: PhantomData};
    pub const KILL_DINOS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00607757, function_type: PhantomData};
    pub const POO_ROCK: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00607871, function_type: PhantomData};
    pub const PERMANENTFLYINGOBJECT: FunctionDef<unsafe extern "cdecl" fn(i32, u32)> = FunctionDef{address: 0x00607a78, function_type: PhantomData};
    pub const ASSIGN_IF_POSITIVE: FunctionDef<unsafe extern "thiscall" fn(*const c_void, i32, u8)> = FunctionDef{address: 0x0060875c, function_type: PhantomData};
    pub const PICK_ATTRACTIVE_ATTRACTION: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const c_void) -> *const u32> = FunctionDef{address: 0x0060b086, function_type: PhantomData};
    pub const CLICK_IMPORT: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, u32, *const u32, u32, u32, *const u32, u32, u32, u32, u32, u32, *const i8)> = FunctionDef{address: 0x0060b4d3, function_type: PhantomData};
    pub const CLICK_CANCEL: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0060b7d3, function_type: PhantomData};
    pub const CLICK_DOWNLOAD: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0060b7f0, function_type: PhantomData};
    pub const SHOW_ZOO_ITEMS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0060baf0, function_type: PhantomData};
    pub const HIDE_ZOO_ITEMS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0060baf8, function_type: PhantomData};
    pub const DOWNLOAD_COMPLETED: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0060bb54, function_type: PhantomData};
    pub const CLICK_ANIMAL_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00610755, function_type: PhantomData};
    pub const CHANGE_HABITAT_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006107ef, function_type: PhantomData};
    pub const IS_ANIMAL_REST_SATISFIER: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x00613426, function_type: PhantomData};
    pub const IS_ANIMAL_BUILDING_SATISFIER: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32) -> bool> = FunctionDef{address: 0x0061349c, function_type: PhantomData};
    pub const EDIT_ADMISSION: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x0061536b, function_type: PhantomData};
    pub const DECREASE_ADMISSION: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00615576, function_type: PhantomData};
    pub const REMOVE_TRICK: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00615609, function_type: PhantomData};
    pub const MOVE_TRICK_UP: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00615662, function_type: PhantomData};
    pub const MOVE_TRICK_DOWN: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x0061569e, function_type: PhantomData};
    pub const SET_SHOW_TIMES: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x006156da, function_type: PhantomData};
    pub const DISABLE_EVERYTHING: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00615794, function_type: PhantomData};
    pub const SET_SHOW_SPECIES: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x006158a0, function_type: PhantomData};
    pub const CHANGE_FILTER_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616076, function_type: PhantomData};
    pub const CHANGE_HELI_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0061615a, function_type: PhantomData};
    pub const UNCLICK_ANIMAL_INFO_FOLLOW: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616231, function_type: PhantomData};
    pub const COMPLETE_CURRENT_GOAL: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616242, function_type: PhantomData};
    pub const SHOW_CREDITS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616290, function_type: PhantomData};
    pub const SHOW_PAGE: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x006162c0, function_type: PhantomData};
    pub const HIDE_CREDITS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616348, function_type: PhantomData};
    pub const CLICK_CASH_UP: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616350, function_type: PhantomData};
    pub const CLICK_CASH_DOWN: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006163b2, function_type: PhantomData};
    pub const EDIT_STARTING_CASH: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00616414, function_type: PhantomData};
    pub const UNCLICK_DEVELOPER_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006169ba, function_type: PhantomData};
    pub const CLICK_ROTATE_LEFT_1: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006169df, function_type: PhantomData};
    pub const CLICK_ROTATE_RIGHT_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00616a9a, function_type: PhantomData};
    pub const ADJUST_CASH: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00616b58, function_type: PhantomData};
    pub const GET_ANIMAL_UNHAPPY_WITH_SCENERY_STRING: FunctionDef<unsafe extern "cdecl" fn(*const u32, i32, *const i32, *const i8) -> *const u32> = FunctionDef{address: 0x00616c3e, function_type: PhantomData};
    pub const CLICK_CATEGORY_LIST: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x006173f3, function_type: PhantomData};
    pub const CHANGE_CBUILDING_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0061750f, function_type: PhantomData};
    pub const SHOW_NCBUILDING_INFO: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x0061794a, function_type: PhantomData};
    pub const CLICK_NCBUILDING_INFO_CLOSE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00617efb, function_type: PhantomData};
    pub const CHANGE_NCBUILDING_NAME: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00617f1b, function_type: PhantomData};
    pub const CLICK_NCBUILDING_UPGRADE: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00617ff2, function_type: PhantomData};
    pub const CHANGE_STAFF_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0061847c, function_type: PhantomData};
    pub const CLICK_REMOVE_STAFF_HABITAT: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618573, function_type: PhantomData};
    pub const CLICK_CLEAR_HABITATS: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x006185d6, function_type: PhantomData};
    pub const CLICK_STAFF_HABITAT_LIST: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x0061861b, function_type: PhantomData};
    pub const CLICK_TERRAFORM_CANCEL: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef{address: 0x00618a22, function_type: PhantomData};
    pub const CHANGE_GUEST_NAME: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef{address: 0x00618a35, function_type: PhantomData};
    pub const CHANGE_ANIMAL_NAME: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618b27, function_type: PhantomData};
    pub const CLICK_ANIMAL_MORE_INFO_BUTTON: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618c02, function_type: PhantomData};
    pub const CLICK_ROTATE_LEFT_2: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618c9c, function_type: PhantomData};
    pub const UNCLICK_INFO_PLAQUE: FunctionDef<unsafe extern "stdcall" fn()> = FunctionDef{address: 0x00618d57, function_type: PhantomData};
    pub const SET_GENUS_CHARACTERISTIC: FunctionDef<unsafe extern "cdecl" fn(i32, i32, i32, i32) -> bool> = FunctionDef{address: 0x00618d7c, function_type: PhantomData};
    pub const IS_ENERGY_SATISFIER: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const i32) -> bool> = FunctionDef{address: 0x00618e3d, function_type: PhantomData};
    pub const IS_TRASH_SATISFIER: FunctionDef<unsafe extern "cdecl" fn(*const c_void, *const i32) -> bool> = FunctionDef{address: 0x00618eb3, function_type: PhantomData};
    pub const OK_TO_TELEPORT_TO: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> bool> = FunctionDef{address: 0x0061aaff, function_type: PhantomData};
    pub const THREAD_DOWNLOAD: FunctionDef<unsafe extern "cdecl" fn(*const u32) -> bool> = FunctionDef{address: 0x0062671e, function_type: PhantomData};
    pub const CONFIGURE_KEYBOARD_SETTINGS: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef{address: 0x00629a38, function_type: PhantomData};
    pub const CRT_FATAL_ERROR_ABORT: FunctionDef<unsafe extern "cdecl" fn(i32) -> u32> = FunctionDef{address: 0x00629f1a, function_type: PhantomData};
    pub const IMM_RELEASE_CONTEXT: FunctionDef<unsafe extern "stdcall" fn(u32, u32) -> bool> = FunctionDef{address: 0x0062c7cd, function_type: PhantomData};
    pub const IMM_NOTIFY_IME: FunctionDef<unsafe extern "stdcall" fn(u32, u32, u32, u32) -> bool> = FunctionDef{address: 0x0062c7d3, function_type: PhantomData};
    pub const IMM_GET_OPEN_STATUS: FunctionDef<unsafe extern "stdcall" fn(u32) -> bool> = FunctionDef{address: 0x0062c7d9, function_type: PhantomData};
    pub const IMM_GET_CONTEXT: FunctionDef<unsafe extern "stdcall" fn(u32) -> u32> = FunctionDef{address: 0x0062c7df, function_type: PhantomData};
}