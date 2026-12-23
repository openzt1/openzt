//! `ZTGameMgr::MenuMusicHandler` reimplementation. A **self-contained leaf class**: every method is called through a fixed address (there is no `MenuMusicHandler` vtable),
//! so detouring this class's own 6 addresses redirects every *non-inlined* caller - all in un-ported,
//! un-detoured `ZTGameMgr` methods (`initMenuMusic`/`startMenuMusic`/`startMenuMusicFade_*`) that stay
//! real vanilla code and never need to change. The exceptions are the sites where the compiler inlined a
//! method body outright instead of calling its address: `startMenuMusicFade_1` contains a full `startFade`
//! copy (reads/writes `fading`/`fade_counter` and makes the vtable calls directly), `startMenuMusic`
//! inlines `shouldNotRestart`, and `~ZTGameMgr` inlines the destructor (its tail-merge block is what
//! `generated.rs` mislabels `MENU_MUSIC_HANDLER_0`). Those never touch the hooked addresses; they stay
//! correct only because this port maintains the struct's raw fields in place (style 1) - and by the same
//! token they would *not* pick up any future change to Rust `start_fade`'s semantics until that wrapper
//! is itself ported.
//!
//! Vanilla-layout-compatible (style 1, per `CLAUDE.md`'s two-style split): real, un-ported vanilla code
//! still walks this struct's raw memory directly to tear it down - `this+0x0` must therefore always hold a
//! real, vanilla-allocated `SNDSound*` (or `0`), which falls out naturally as long as every mutator here
//! writes through vanilla's own allocator/constructors rather than substituting Rust-owned state.
//!
//! The port covers the struct, constructor, `init`, `startPlay`/`startFade`, `update`, and the
//! destructor's sound teardown ([`MenuMusicHandler::destruct`], direct-call only). The destructor itself
//! has nothing to hook: it is inlined into `~ZTGameMgr` (whose tail-merge block is what `generated.rs`
//! mislabels `MENU_MUSIC_HANDLER_0`) and has no standalone Windows address, so the outer block free
//! stays with the caller, as it does in `~ZTGameMgr`'s own tail.

use openzt_detour::generated::{
    bfinifile::READ,
    standalone::OPERATOR_NEW,
    ztgamemgr_menumusichandler::{
        INIT, MENU_MUSIC_HANDLER_1 as CONSTRUCTOR, START_FADE, START_PLAY, UPDATE,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    sound::{sndsound, Sound, SoundManager},
    util::{get_from_memory, ref_from_memory},
    vanilla_string::VanillaString,
    write_live,
};

/// `GLOBAL_DX8SndMgr`'s RVA - a raw pointer-typed global (one dereference gives the live `DX8SndMgr*`
/// singleton) at `0x006380a8`. Used by [`MenuMusicHandler::init`] as the
/// `this` for `DX8SndMgr::attempt` (`MenuMusicHandler_init.asm`'s `MOV ECX, dword ptr GLOBAL_DX8SndMgr`
/// before that call) - same one-level-of-indirection shape as `ztgamemgr.rs`'s own
/// `GLOBAL_ZTSCENARIOMGR_RVA`/`GLOBAL_ZTAPP_RVA`.
const GLOBAL_DX8SNDMGR_RVA: u32 = 0x006380a8 - 0x400000;

/// Real allocation size `0x14`, confirmed directly by `ZTGameMgr_initMenuMusic.c`'s
/// `operator_new(0x14)` call (not merely inferred from the constructor's own field writes, which stop at
/// offset `0x10`).
#[repr(C)]
pub struct MenuMusicHandler {
    sound_ptr: u32,               // 0x0 - SNDSound*, 0 when none
    fading: u8,                   // 0x4
    _pad1: [u8; 3],
    fade_counter: i32,            // 0x8
    ini_menu_music_disabled: u8,  // 0xc
    _pad2: [u8; 3],
    warmup_ticks: i32,            // 0x10
    pub _live: crate::util::LiveMemory,
}

const _: () = assert!(std::mem::size_of::<MenuMusicHandler>() == 0x14);

impl MenuMusicHandler {
    /// Reimplementation of `ZTGameMgr::MenuMusicHandler::MenuMusicHandler`, per
    /// `MenuMusicHandler_MenuMusicHandler.c`/`.asm`. Zeroes `sound_ptr`/`fading`/`fade_counter`/
    /// `warmup_ticks`, then resolves `ini_menu_music_disabled` from a real
    /// `BFIniFile::read("UI", "noMenuMusic", 0)` call - built from two temporary, real-vanilla-constructed
    /// `std::string`s ([`VanillaString`]), exactly matching vanilla's own stack-string construction, torn
    /// down again before returning.
    pub fn construct(&self) {
        write_live!(self, sound_ptr, 0);
        write_live!(self, fading, 0);
        write_live!(self, fade_counter, 0);
        write_live!(self, warmup_ticks, 0);

        let section = VanillaString::new("UI");
        let key = VanillaString::new("noMenuMusic");
        let result = unsafe { READ.original()(section.as_ptr(), key.as_ptr(), 0) };
        write_live!(self, ini_menu_music_disabled, (result == 1) as u8);
    }

    /// Reimplementation of `ZTGameMgr::MenuMusicHandler::init`, per `MenuMusicHandler_init.c`/`.asm`.
    ///
    /// The real function takes two stack args (`RET 0x8`): `filename` (a real vanilla C string, typed
    /// `u32` in the generated entry, so cast at the detour boundary) and `attenuation` (an `i32`,
    /// forwarded unchanged to `SNDSound::setBaseAttenuation` on success).
    ///
    /// Faithfully reproduces one vanilla oddity: releasing an existing, currently-*playing* `sound_ptr`
    /// (`stop()` + slot-0 `release(1)`) does **not** clear `self.sound_ptr` afterwards - if
    /// `ini_menu_music_disabled` is set, this function returns early with `sound_ptr` still pointing at
    /// the just-released (and potentially now-dangling) `SNDSound`, exactly matching vanilla's own control
    /// flow. Not fixed here - this port preserves vanilla behavior verbatim, bugs included.
    pub fn init(&self, filename: *const i8, attenuation: i32) -> bool {
        if self.sound_ptr != 0 && Sound(self.sound_ptr).is_playing() {
            Sound(self.sound_ptr).stop();
            if self.sound_ptr != 0 {
                Sound(self.sound_ptr).delete();
            }
        }

        if self.ini_menu_music_disabled != 0 {
            return false;
        }

        let new_sound = unsafe { OPERATOR_NEW.original()(0x8) } as u32;
        if new_sound != 0 {
            sndsound::construct(new_sound);
        }

        write_live!(self, sound_ptr, new_sound);
        if new_sound == 0 {
            return false;
        }
        write_live!(self, fade_counter, 0);
        write_live!(self, fading, 0);

        let dx8sndmgr_ptr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + GLOBAL_DX8SNDMGR_RVA);
        let success = SoundManager(dx8sndmgr_ptr).attempt(new_sound, filename);
        if success {
            Sound(new_sound).set_base_attenuation(attenuation);
        }
        success
    }

    /// Reimplementation of `ZTGameMgr::MenuMusicHandler::startPlay`, per
    /// `MenuMusicHandler_startPlay.c`/`.asm`.
    ///
    /// No-op when `ini_menu_music_disabled` is set or `sound_ptr` is null. Otherwise: if the `SNDSound` is
    /// still [`Sound::valid`] but not [`Sound::is_playing`], (re)starts it looped. Then - unconditionally,
    /// including when `valid` answered false, exactly matching vanilla's control flow - clears
    /// `fading`/`fade_counter` and sets the fade attenuation and volume to `0`.
    pub fn start_play(&self) {
        if self.ini_menu_music_disabled != 0 || self.sound_ptr == 0 {
            return;
        }
        let sound = Sound(self.sound_ptr);
        if sound.valid() && !sound.is_playing() {
            sound.play_looped();
        }
        write_live!(self, fading, 0);
        write_live!(self, fade_counter, 0);
        sound.set_fade_attenuation(0);
        sound.set_volume(0);
    }

    /// Reimplementation of `ZTGameMgr::MenuMusicHandler::startFade`, per
    /// `MenuMusicHandler_startFade.c`/`.asm`. Arms the fade (`fading = 1`, `fade_counter = 0`) - but only
    /// when not already fading, `sound_ptr` is non-null, and the sound reports currently playing; otherwise
    /// a complete no-op.
    pub fn start_fade(&self) {
        if self.fading != 0 || self.sound_ptr == 0 {
            return;
        }
        if Sound(self.sound_ptr).is_playing() {
            write_live!(self, fading, 1);
            write_live!(self, fade_counter, 0);
        }
    }

    /// Reimplementation of `ZTGameMgr::MenuMusicHandler::update`, per `MenuMusicHandler_update.c`/`.asm`.
    /// A no-op unless a fade is armed (`fading != 0` - the `.asm`'s very first test, `MOV AL,[ESI+4]` /
    /// `TEST AL,AL`) and a `SNDSound` is present. Then a
    /// two-phase state machine:
    ///
    /// 1. A fixed 5-tick warm-up delay (`warmup_ticks < 5` -> increment and return, signed `JL`), matching
    ///    `ztadvterrainmgr.rs`'s own precedent for this kind of tick-gated state machine.
    /// 2. Once warm: `delta >= 2000` returns untouched (unsigned `JNC`); otherwise accumulate
    ///    [`fade_increment`] into `fade_counter`, and either complete the fade (`fade_counter > 3000`,
    ///    signed `JG`) or set the fade attenuation to the updated counter and the volume to a constant `0`.
    ///
    /// The completion branch is gated harder than it looks: **every** field clear
    /// and the sound teardown sit *inside* the [`Sound::is_playing`] check (`JZ` past the whole block in the
    /// `.asm`), not after it - if the sound reports not playing, a `fade_counter` past 3000 is left as-is
    /// and nothing at all happens. Only inside that gate: `fading` = 0, `fade_counter` = 0, [`Sound::stop`],
    /// then - preserving vanilla's own redundant re-check of `sound_ptr`, exactly like [`init`]'s release
    /// branch - [`Sound::delete`], then `sound_ptr` = 0.
    /// That final gate is unreachable live in the test battery without genuinely playing audio (see
    /// `MENUMUSICHANDLER_UPDATE`'s doc comment), but is the same release shape [`init`]/[`destruct`] already
    /// exercise for real.
    pub fn update(&self, delta: u32) {
        if self.fading == 0 || self.sound_ptr == 0 {
            return;
        }
        if self.warmup_ticks < 5 {
            write_live!(self, warmup_ticks, self.warmup_ticks + 1);
            return;
        }
        if delta >= 2000 {
            return;
        }

        let fade_counter = self.fade_counter + fade_increment(delta);
        write_live!(self, fade_counter, fade_counter);
        if fade_counter > 3000 {
            let sound = Sound(self.sound_ptr);
            if sound.is_playing() {
                write_live!(self, fading, 0);
                write_live!(self, fade_counter, 0);
                sound.stop();
                if self.sound_ptr != 0 {
                    sound.delete();
                }
                write_live!(self, sound_ptr, 0);
            }
            return;
        }

        let sound = Sound(self.sound_ptr);
        sound.set_fade_attenuation(fade_counter);
        sound.set_volume(0);
    }

    /// Ports the dtor Ghidra exports as `~MenuMusicHandler` (really `~ZTGameMgr`'s tail-merge block with
    /// the dtor inlined - see the module doc comment; never call that address), per
    /// `MenuMusicHandler_~MenuMusicHandler.asm`: stops `sound_ptr`'s `SNDSound` when it reports currently
    /// playing, then [`Sound::delete`]s it, with the same redundant `sound_ptr` re-check before the release
    /// as [`init`]/[`update`] render it. Leaves `sound_ptr` itself untouched, matching vanilla - the caller frees the block
    /// right after (in `~ZTGameMgr`'s tail, via `operator_delete`).
    pub fn destruct(&self) {
        if self.sound_ptr != 0 {
            if Sound(self.sound_ptr).is_playing() {
                Sound(self.sound_ptr).stop();
            }
            if self.sound_ptr != 0 {
                Sound(self.sound_ptr).delete();
            }
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn sound_ptr(&self) -> u32 {
        self.sound_ptr
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn fading(&self) -> u8 {
        self.fading
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn fade_counter(&self) -> i32 {
        self.fade_counter
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn ini_menu_music_disabled(&self) -> u8 {
        self.ini_menu_music_disabled
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn warmup_ticks(&self) -> i32 {
        self.warmup_ticks
    }
}

/// `update`'s per-tick fade increment: `(int)((double)delta * 0.5)`. `MenuMusicHandler_update.asm` shows
/// MSVC's classic `_ftol` double-to-int sequence (`FSTCW` / `OR AH,0xc` / `FLDCW` / `FISTP` / restore) -
/// the `OR AH,0xc` sets the x87 rounding control to `11b` = truncate toward zero, i.e. a plain `(int)`
/// cast - while `MenuMusicHandler_update.c` renders the same idiom as `ROUND(...)`: Ghidra doesn't model
/// the control-word change and renders every `FISTP` as round-to-nearest. The `.asm` is ground truth, so
/// this is a truncate, not a round - they differ for every odd `delta` (1999 * 0.5 = 999.5 -> 999, not
/// 1000), which is exactly what the unit tests below pin. Rust's `f64 as i32` truncates toward zero,
/// matching `FISTP`-chop for every value this can see (`delta < 2000` at the only call site, so the
/// result is far inside `i32` range).
fn fade_increment(delta: u32) -> i32 {
    (delta as f64 * 0.5) as i32
}

#[detour_mod]
mod menu_music_handler_detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "fastcall" fn constructor(this: *const u32) -> *const u32 {
        unsafe { ref_from_memory::<MenuMusicHandler>(this) }.construct();
        this
    }

    #[detour(INIT)]
    unsafe extern "thiscall" fn init(this: *const u32, filename: u32, attenuation: i32) -> u32 {
        unsafe { ref_from_memory::<MenuMusicHandler>(this) }.init(filename as *const i8, attenuation) as u32
    }

    #[detour(START_PLAY)]
    unsafe extern "thiscall" fn start_play(this: *const u32) {
        unsafe { ref_from_memory::<MenuMusicHandler>(this) }.start_play();
    }

    #[detour(START_FADE)]
    unsafe extern "fastcall" fn start_fade(this: *const u32) {
        unsafe { ref_from_memory::<MenuMusicHandler>(this) }.start_fade();
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32, delta: u32) {
        unsafe { ref_from_memory::<MenuMusicHandler>(this) }.update(delta);
    }

    /// Live-test access to the real vanilla bodies. Once
    /// `init_detours()` has patched these five addresses, `.original()` on them re-enters the Rust
    /// detours above instead of reaching vanilla in release builds (it's a raw address cast there -
    /// the exact trap `reimplementation_tests::init()`'s ztawardmgr comment documents); debug builds
    /// route `.original()` through the registry's trampolines, but these `*_DETOUR.call` trampolines
    /// stay because the battery's "real vanilla" pole must be genuine vanilla in **every** profile.
    /// This lives inside the detour module because the generated `*_DETOUR` statics are
    /// module-private.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: *const u32) -> *const u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this) }
        }

        pub(crate) fn init(this: *const u32, filename: u32, attenuation: i32) -> u32 {
            unsafe { super::INIT_DETOUR.call(this, filename, attenuation) }
        }

        pub(crate) fn start_play(this: *const u32) {
            unsafe { super::START_PLAY_DETOUR.call(this) }
        }

        pub(crate) fn start_fade(this: *const u32) {
            unsafe { super::START_FADE_DETOUR.call(this) }
        }

        pub(crate) fn update(this: *const u32, delta: u32) {
            unsafe { super::UPDATE_DETOUR.call(this, delta) }
        }
    }
}

/// Registers this module's live detours. Does **not** detour the destructor - there is no destructor
/// function to detour: `MENU_MUSIC_HANDLER_0` in `generated.rs` (`0x00504e27`) is actually `~ZTGameMgr`'s
/// tail-merge block containing the inlined dtor (see the module doc comment), so hooking or calling it
/// would run mid-`~ZTGameMgr` code under a wrong register contract.
pub fn init() {
    if let Err(e) = unsafe { menu_music_handler_detours::init_detours() } {
        error!("Failed to initialise ztgamemgr_menumusichandler detours: {e:?}");
    }
}

/// Live-comparison test support for `reimplementation_tests`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::standalone::OPERATOR_DELETE;

    use super::*;

    /// Allocates a fresh, uninitialized `0x14`-byte block via the real vanilla allocator - callers must
    /// run either the real constructor (`CONSTRUCTOR.original()`) or [`MenuMusicHandler::construct`] on it
    /// before reading any field.
    pub(crate) fn allocate_uninitialized() -> *mut MenuMusicHandler {
        unsafe { OPERATOR_NEW.original()(0x14) as *mut MenuMusicHandler }
    }

    /// Frees a standalone instance built via [`allocate_uninitialized`] plus (real or reimplemented)
    /// construction, **without calling any vanilla destructor path**. There is no real vanilla
    /// `MenuMusicHandler` destructor to call: the export Ghidra labels `~MenuMusicHandler`
    /// (`generated.rs`'s `MENU_MUSIC_HANDLER_0`, `0x00504e27`) is actually `~ZTGameMgr`'s tail-merge
    /// block with the dtor inlined - its first lines do the real, structurally-sound
    /// `sound_ptr` teardown (`if (sound_ptr) { if (isPlaying()) stop(); release(); }`), but the rest is
    /// `~ZTGameMgr`'s own tail (`operator_delete` on `EDI` = the handler pointer, a `BFMgr` vtable store
    /// through `ESI` = `~ZTGameMgr`'s `this`, entered via `~ZTGameMgr`'s `JMP`/`JZ` with its own stack
    /// layout). Calling `.original()` on this address outside that context would run `~ZTGameMgr`'s tail
    /// against whatever `EDI`/`ESI` happen to hold - unpredictable memory corruption - so this helper
    /// never does. Safe only because every caller in this module's own tests goes through `construct()`,
    /// which never calls `init()` and therefore always leaves `sound_ptr` at `0` - tests that *do*
    /// exercise `init()` must tear down through [`destroy_standalone_after_init`] instead (mirroring the
    /// export's *sound* teardown lines, not its `~ZTGameMgr` tail).
    pub(crate) fn destroy_standalone(ptr: *mut MenuMusicHandler) {
        if ptr.is_null() {
            return;
        }
        unsafe { OPERATOR_DELETE.original()(ptr as u32) };
    }

    /// Frees a standalone instance built via [`allocate_uninitialized`] plus construction **and** a
    /// call to [`MenuMusicHandler::init`] (real or reimplemented) that allocated `sound_ptr`: tears the
    /// `SNDSound` down through [`MenuMusicHandler::destruct`] - the real ported dtor logic, whose
    /// release reaches real vanilla - then frees the outer block. Both sides allocate `sound_ptr`
    /// through the same real vanilla `OPERATOR_NEW`, so releasing it through vanilla `SNDSound` is
    /// always allocator-safe. Like [`destroy_standalone`], this never touches the misattributed
    /// `MENU_MUSIC_HANDLER_0` export (really `~ZTGameMgr`'s tail-merge block - see [`destroy_standalone`]).
    pub(crate) fn destroy_standalone_after_init(ptr: *mut MenuMusicHandler) {
        if ptr.is_null() {
            return;
        }
        unsafe { (*ptr).destruct() };
        unsafe { OPERATOR_DELETE.original()(ptr as u32) };
    }

    /// Trampolines to the real vanilla bodies for the battery's "real vanilla" pole once
    /// `reimplementation_tests::init()` has installed this module's detours - `.original()` on the
    /// five hooked addresses is a raw cast in release, so it would re-enter the Rust detours there
    /// (debug `.original()` routes correctly, but the vanilla pole must hold in every profile - see
    /// `menu_music_handler_detours::test_real`'s doc comment).
    pub(crate) fn real_constructor(this: *const u32) -> *const u32 {
        menu_music_handler_detours::test_real::constructor(this)
    }

    pub(crate) fn real_init(this: *const u32, filename: u32, attenuation: i32) -> u32 {
        menu_music_handler_detours::test_real::init(this, filename, attenuation)
    }

    pub(crate) fn real_start_play(this: *const u32) {
        menu_music_handler_detours::test_real::start_play(this)
    }

    pub(crate) fn real_start_fade(this: *const u32) {
        menu_music_handler_detours::test_real::start_fade(this)
    }

    pub(crate) fn real_update(this: *const u32, delta: u32) {
        menu_music_handler_detours::test_real::update(this, delta)
    }

    /// `(name, is_enabled)` per detour - see `menu_music_handler_detours::status`.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        menu_music_handler_detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::fade_increment;

    /// Pins [`fade_increment`]'s truncate-toward-zero semantics against `MenuMusicHandler_update.c`'s
    /// `ROUND(...)` misrendering - the odd-`delta` cases are the discriminators (a real `.round()` would
    /// produce 1 and 1000 for the middle two), per the helper's own doc comment.
    #[test]
    fn fade_increment_truncates_toward_zero() {
        assert_eq!(fade_increment(0), 0);
        assert_eq!(fade_increment(1), 0);
        assert_eq!(fade_increment(2), 1);
        assert_eq!(fade_increment(1999), 999);
        assert_eq!(fade_increment(2000), 1000);
    }
}
