use std::{
    ffi::{c_char, CStr, CString},
    fmt, marker,
    path::PathBuf,
    ptr,
};

#[cfg(target_os = "windows")]
use windows::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS};

/// Allows memory utility functions to accept either raw `u32` addresses or typed raw pointers.
/// On 32-bit Windows all pointers are 4 bytes, so a pointer's numeric value is a valid `u32` address.
pub trait MemAddr: Copy {
    fn as_u32(self) -> u32;
}
impl MemAddr for u32 {
    fn as_u32(self) -> u32 { self }
}
impl<T> MemAddr for *const T {
    fn as_u32(self) -> u32 { self as u32 }
}
impl<T> MemAddr for *mut T {
    fn as_u32(self) -> u32 { self as u32 }
}

/// Display wrapper for memory addresses. Accepts any `MemAddr` (u32 or raw pointer).
/// Use in format strings instead of `ptr as u32`:
///   info!("{:#x}", Addr::of(this_ptr));
pub struct Addr(pub u32);

impl Addr {
    pub fn of(addr: impl MemAddr) -> Self { Addr(addr.as_u32()) }
}

impl fmt::LowerHex for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::LowerHex::fmt(&self.0, f) }
}
impl fmt::UpperHex for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::UpperHex::fmt(&self.0, f) }
}
impl fmt::Display for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{:#010x}", self.0) }
}

/// Zero-sized; makes the containing struct `!Freeze`, so `&T` over live game memory is not
/// emitted as noalias+readonly (vanilla calls may rewrite any field while a `&T` is live).
///
/// Every `#[repr(C)]` struct reached through [`ref_from_memory`]/[`mut_from_memory`]/`globals()` carries
/// one as its last field. A struct that embeds another marked struct inherits the property, so only the
/// base needs it.
#[derive(Default)]
pub struct LiveMemory(std::cell::UnsafeCell<()>);

unsafe impl Sync for LiveMemory {}

impl Clone for LiveMemory {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl fmt::Debug for LiveMemory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LiveMemory")
    }
}

pub unsafe fn ref_from_memory<T>(address: impl MemAddr) -> &'static T {
    unsafe { &*(address.as_u32() as *const T) }
}

pub unsafe fn mut_from_memory<T>(address: impl MemAddr) -> &'static mut T {
    unsafe { &mut *(address.as_u32() as *mut T) }
}

pub fn get_from_memory<T>(address: impl MemAddr) -> T {
    unsafe { ptr::read_volatile(address.as_u32() as *const T) }
}

pub fn checked_get_from_memory<T: Checkable>(address: impl MemAddr) -> anyhow::Result<T> {
    let addr = address.as_u32();
    T::check(addr)?;
    Ok(unsafe { ptr::read_volatile(addr as *const T) })
}

pub fn save_to_memory<T>(address: impl MemAddr, value: T) {
    unsafe { ptr::write_volatile(address.as_u32() as *mut T, value) };
}

/// Volatile write of `$this.$field`, sound through `&self` on a [`LiveMemory`] struct (vanilla may
/// rewrite any field while a `&T` is live - see `LiveMemory`'s docs). `addr_of!` gives the field's real
/// type, so the value must match it exactly; there's no `T` for a caller to get wrong.
#[macro_export]
macro_rules! write_live {
    ($this:expr, $field:ident, $value:expr) => {{
        let field = ::core::ptr::addr_of!($this.$field);
        let value = $value;
        unsafe { field.cast_mut().write_volatile(value) }
    }};
}

/// Volatile write through a raw pointer taken with `addr_of!` over a place inside a `LiveMemory`
/// struct - the indexed-element counterpart to [`write_live!`], whose `$field:ident` doesn't accept an
/// array-indexing place expression (e.g. `self.arr[i]`). Call as
/// `write_live_ptr(::core::ptr::addr_of!(self.arr[i]), value)`; `T` is inferred from the pointer, so the
/// value must match the indexed element's real type exactly.
pub unsafe fn write_live_ptr<T>(ptr: *const T, value: T) {
    unsafe { ptr.cast_mut().write_volatile(value) }
}

/// Interprets a raw vanilla return value as a bool using only its low byte, ignoring the upper 3 bytes.
/// Ghidra frequently decompiles a function that really only sets `AL` as
/// `return CONCAT31((int3)(garbage >> 8), local_flag)` (or the sibling shape `some_reg & 0xffffff00`,
/// forcing the low byte to a fixed value while leaving the upper bytes as whatever was already in the
/// register) - an explicitly undefined/garbage upper 3 bytes around the one real byte. Real vanilla
/// callers always match this with `TEST AL, AL` (low byte only); comparing the full return value against
/// `0` is a genuine bug that happens to work whenever the garbage bytes are zero and silently breaks once
/// they aren't. Found twice so far - `ZooStatus::fChance` and `ZTHabitatMgr::createHabitat`'s
/// `doTankCheck`/`ZTTankExhibit::removeIllegalEntities` reads - see `CLAUDE.md`'s reimplementation-pattern
/// section. Always check the raw decompile's own `return` statements for `CONCAT31`/`extraout_*` before
/// deciding whether a given call needs this instead of a plain `!= 0`.
pub fn low_byte_bool(value: u32) -> bool {
    (value & 0xff) != 0
}

/// The address in the slot at byte `offset` of `object`'s vtable.
pub fn vtable_slot(object: u32, offset: u32) -> u32 {
    get_from_memory(get_from_memory::<u32>(object) + offset)
}

/// `address` as the function pointer type `F`, for calls through a pointer only known at run time. A fixed vanilla
/// address belongs in `generated.rs` instead.
///
/// # Safety
/// `F` must be the signature and ABI of the function at `address`.
pub unsafe fn function_at<F: Copy>(address: u32) -> F {
    const { assert!(std::mem::size_of::<F>() == std::mem::size_of::<u32>()) };
    unsafe { std::mem::transmute_copy(&address) }
}

/// The virtual method in the slot at byte `offset` of `object`'s vtable, as the function pointer type `F`.
///
/// # Safety
/// `F` must be the slot's signature and ABI.
pub unsafe fn virtual_method<F: Copy>(object: u32, offset: u32) -> F {
    unsafe { function_at(vtable_slot(object, offset)) }
}

/// A world coordinate as the tile it lies in: the value divided by `64` rounding toward zero, which is how vanilla
/// emits it (`(v + ((v >> 31) & 0x3f)) >> 6`). A negative coordinate in `-63..=-1` is tile `0`, not `-1`.
pub fn world_to_tile(value: i32) -> i32 {
    value.wrapping_add((value >> 31) & 0x3f) >> 6
}

/// `x` or `y` of a world position reduced to the position inside its tile: the C remainder by `64`, so a negative value
/// stays negative.
pub fn position_in_tile_xy(value: i32) -> i32 {
    value.wrapping_rem(64)
}

/// `z` of a world position reduced to the height inside its tile: the C remainder by `16`, with `16` added when `z` is
/// negative (`-1` gives `15`, `-16` gives `16`), as vanilla's `AND 0x8000000f` / `DEC; OR -16; INC` sequence does.
pub fn position_in_tile_z(value: i32) -> i32 {
    let remainder = value.wrapping_rem(16);
    if value < 0 {
        remainder.wrapping_add(16)
    } else {
        remainder
    }
}

/// A world position reduced to the position inside its tile.
pub fn position_in_tile(x: i32, y: i32, z: i32) -> [i32; 3] {
    [position_in_tile_xy(x), position_in_tile_xy(y), position_in_tile_z(z)]
}

#[cfg(test)]
mod tile_position_tests {
    use super::{position_in_tile, world_to_tile};

    #[test]
    fn position_in_tile_follows_c_remainders() {
        assert_eq!(position_in_tile(0, 0, 0), [0, 0, 0]);
        assert_eq!(position_in_tile(130, 64, 33), [2, 0, 1]);
        assert_eq!(position_in_tile(-130, -1, 16), [-2, -1, 0]);
        assert_eq!(position_in_tile(-64, -63, 0), [0, -63, 0]);
        assert_eq!(position_in_tile(5, 5, -1), [5, 5, 15]);
        assert_eq!(position_in_tile(5, 5, -16), [5, 5, 16]);
        assert_eq!(position_in_tile(5, 5, -17), [5, 5, 15]);
        assert_eq!(position_in_tile(i32::MIN, i32::MAX, i32::MIN), [0, 63, 16]);
    }

    #[test]
    fn world_to_tile_truncates_toward_zero() {
        assert_eq!(world_to_tile(0), 0);
        assert_eq!(world_to_tile(63), 0);
        assert_eq!(world_to_tile(64), 1);
        assert_eq!(world_to_tile(-1), 0);
        assert_eq!(world_to_tile(-63), 0);
        assert_eq!(world_to_tile(-64), -1);
        assert_eq!(world_to_tile(-127), -1);
        assert_eq!(world_to_tile(-128), -2);
        assert_eq!(world_to_tile(i32::MAX), i32::MAX / 64);
        assert_eq!(world_to_tile(i32::MIN), i32::MIN / 64);
        for value in [-200, -65, -64, -1, 0, 1, 63, 64, 65, 200] {
            assert_eq!(world_to_tile(value), value / 64);
        }
    }
}

/// MSVC `_ftol2`'s float-to-`int` conversion, which vanilla emits as `(int)(longlong)f`: truncate toward
/// zero to a 64-bit integer (`FISTP qword` with the truncation rounding mode), then keep the low 32
/// bits. A NaN, an infinity or a magnitude of 2^63 or more yields x87's "integer indefinite"
/// (`0x8000_0000_0000_0000`), whose low dword is `0`. Rust's `f as i32` instead saturates (and maps
/// NaN to `0`), so the two disagree for any value outside the `i32` range.
pub fn ftol_low32(value: f32) -> i32 {
    let truncated = value.trunc();
    if !(i64::MIN as f32..-(i64::MIN as f32)).contains(&truncated) {
        return 0;
    }
    (truncated as i64) as i32
}

/// [`ftol_low32`] for an `f64` (x87 double) operand.
pub fn ftol_low32_f64(value: f64) -> i32 {
    let truncated = value.trunc();
    if !(i64::MIN as f64..-(i64::MIN as f64)).contains(&truncated) {
        return 0;
    }
    (truncated as i64) as i32
}

#[cfg(test)]
mod ftol_tests {
    use super::{ftol_low32, ftol_low32_f64};

    #[test]
    fn f64_variant_matches_the_f32_rules() {
        assert_eq!(ftol_low32_f64(-1.9), -1);
        assert_eq!(ftol_low32_f64(4_294_967_296.0), 0);
        assert_eq!(ftol_low32_f64(3_221_225_472.0), -1_073_741_824);
        assert_eq!(ftol_low32_f64(f64::NAN), 0);
        assert_eq!(ftol_low32_f64(f64::INFINITY), 0);
        assert_eq!(ftol_low32_f64(9.3e18), 0);
    }

    #[test]
    fn in_range_values_truncate_toward_zero() {
        assert_eq!(ftol_low32(0.0), 0);
        assert_eq!(ftol_low32(1.9), 1);
        assert_eq!(ftol_low32(-1.9), -1);
        assert_eq!(ftol_low32(2_147_483_520.0), 2_147_483_520);
        assert_eq!(ftol_low32(-2_147_483_648.0), i32::MIN);
    }

    #[test]
    fn values_beyond_i32_wrap_through_the_64_bit_result() {
        assert_eq!(ftol_low32(4_294_967_296.0), 0);
        assert_eq!(ftol_low32(4_294_967_296.0 + 8_589_934_592.0), 0);
        assert_eq!(ftol_low32(3_221_225_472.0), -1_073_741_824);
    }

    #[test]
    fn out_of_64_bit_range_and_non_finite_values_give_zero() {
        assert_eq!(ftol_low32(f32::from_bits(0xe0e0_e0e0)), 0);
        assert_eq!(ftol_low32(f32::NEG_INFINITY), 0);
        assert_eq!(ftol_low32(f32::INFINITY), 0);
        assert_eq!(ftol_low32(f32::NAN), 0);
        assert_eq!(ftol_low32(-9.223_372_036_854_775_808e18), 0);
    }
}

/// The function the game's import table holds at `rva`.
///
/// # Safety
/// `F` is a function pointer type matching that import.
pub unsafe fn game_import<F: Copy>(rva: u32) -> F {
    let target: u32 = get_from_memory(crate::globals::get_module_base("zoo.exe") as u32 + rva);
    unsafe { std::mem::transmute_copy(&target) }
}

#[cfg(target_os = "windows")]
pub fn save_to_protected_memory<T>(address: u32, value: T) -> anyhow::Result<()> {
    unsafe {
        {
            let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
            VirtualProtect(address as *mut _, std::mem::size_of::<T>(), PAGE_EXECUTE_READWRITE, &mut old_protect)?;
            ptr::write(address as *mut _, value);
            VirtualProtect(address as *mut _, std::mem::size_of::<T>(), old_protect, &mut old_protect)?;
        }
    }
    Ok(())
}

pub fn get_base_path() -> PathBuf {
    let mut exe_location = std::env::current_exe().unwrap();
    exe_location.pop();
    exe_location
}

pub fn get_ini_path() -> PathBuf {
    let mut exe_location = get_base_path();
    exe_location.push("zoo.ini");
    exe_location
}

/// Loads `zoo.ini` with `#` comments.
///
/// Reads once, as the game does. Only a sharded test run (`OPENZT_TEST_SHARDED`, set by
/// `./openzt.bat test-shards`) retries briefly on a read error or a truncated file, because several
/// `zoo.exe` processes then flush the same `zoo.ini` through `WritePrivateProfileStringA`. An
/// ordinary install whose `zoo.ini` lacks `[resource] path` fails at once instead of waiting.
pub fn load_zoo_ini() -> Result<openzt_configparser::ini::Ini, String> {
    const SHARDED_ATTEMPTS: usize = 20;
    const RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(25);
    let max_attempts = if std::env::var_os("OPENZT_TEST_SHARDED").is_some() { SHARDED_ATTEMPTS } else { 1 };

    let ini_path = get_ini_path();
    let mut last_err = String::new();
    for attempt in 0..max_attempts {
        let mut zoo_ini = openzt_configparser::ini::Ini::new();
        zoo_ini.set_comment_symbols(&['#']);
        match zoo_ini.load(&ini_path) {
            Ok(_) => {
                if zoo_ini.get("resource", "path").is_some() || attempt + 1 == max_attempts {
                    return Ok(zoo_ini);
                }
                last_err = format!("{} missing [resource] path", ini_path.display());
            }
            Err(e) => {
                last_err = e;
            }
        }
        if attempt + 1 < max_attempts {
            std::thread::sleep(RETRY_DELAY);
        }
    }
    Err(last_err)
}

#[cfg(target_os = "windows")]
pub fn patch_nop(address: u32) -> anyhow::Result<()> {
    unsafe {
        {
            let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
            VirtualProtect(address as *mut _, 1, PAGE_EXECUTE_READWRITE, &mut old_protect)?;
            ptr::write(address as *mut _, 0x90u8);
            VirtualProtect(address as *mut _, 1, old_protect, &mut old_protect)?;
        }
    }
    Ok(())
}

pub fn get_string_from_memory_with_size(address: u32, size: u32) -> String {
    get_string_from_memory_bounded(address, address + size, address + size)
}

pub fn get_string_from_memory_bounded(start: u32, end: u32, buffer_end: u32) -> String {
    crate::encoding_utils::decode_game_text(&get_bytes_from_memory_bounded(start, end, buffer_end))
}

/// The bytes of a game string up to its NUL or either end.
fn get_bytes_from_memory_bounded(start: u32, end: u32, buffer_end: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut char_address = start;
    while char_address < end && char_address < buffer_end {
        let byte = get_from_memory::<u8>(char_address);
        if byte == 0 {
            break;
        }
        bytes.push(byte);
        char_address += 1;
    }
    bytes
}

pub fn get_string_from_memory(address: impl MemAddr) -> String {
    let mut bytes = Vec::new();
    let mut char_address = address.as_u32();
    while {
        let byte = get_from_memory::<u8>(char_address);
        byte != 0
    } {
        bytes.push(get_from_memory::<u8>(char_address));
        char_address += 1;
    }
    crate::encoding_utils::decode_game_text(&bytes)
}

pub fn save_string_to_memory(address: impl MemAddr, string: &str) {
    let encoded_bytes = crate::encoding_utils::encode_to_ansi(string);
    let mut char_address = address.as_u32();
    for byte in encoded_bytes {
        save_to_memory::<u8>(char_address, byte);
        char_address += 1;
    }
    save_to_memory::<u8>(char_address, 0);
}

/// Writes `string` for the game into a buffer of `capacity` bytes, the NUL included: cut to fit without splitting a
/// character. Returns the bytes written before the NUL.
pub fn save_string_to_memory_bounded(address: impl MemAddr, string: &str, capacity: usize) -> u32 {
    let Some(max_bytes) = capacity.checked_sub(1) else {
        return 0;
    };
    let encoded = crate::encoding_utils::encode_bounded(string, crate::encoding_utils::game_encoding(), max_bytes);
    let start = address.as_u32();
    for (offset, &byte) in encoded.iter().enumerate() {
        save_to_memory::<u8>(start + offset as u32, byte);
    }
    save_to_memory::<u8>(start + encoded.len() as u32, 0);
    encoded.len() as u32
}

// TODO: What else should we have here?
// TODO: Impl for ZTString (rename this), ZTShortString and a simple cstr/*const c_char wrapper?
// TODO: Should implement helper methods for any struct that implements ZTString, this should just be the minimum interface requried
pub trait ZTString {
    fn len(&self) -> usize;
    fn capacity(&self) -> usize;
    fn replace(&self, new_string: String) -> anyhow::Result<()>;
    fn get_cstr(&self) -> &CStr;
    fn copy_to_string(&self) -> String;
}

/// `#[repr(C)]`, sometimes embedded live inside vanilla memory (e.g. `BFEntity::name` at `+0x108`) and
/// sometimes a plain Rust-owned value (e.g. `ZTResearchProgram::cached_name`, built via
/// [`ZTBufferString::from_raw_parts`]) - carries the [`LiveMemory`] marker unconditionally, since marking
/// a Rust-owned instance `!Freeze` is always sound (just forgoes an optimization the compiler wasn't
/// entitled to make anyway), while omitting it on the live-embedded case would let `replace`'s field write
/// below be miscompiled.
#[derive(Debug, Clone)]
#[repr(C)]
pub struct ZTBufferString {
    start_ptr: u32,
    end_ptr: u32,
    buffer_end_ptr: u32,
    pub _live: LiveMemory,
}

impl ZTBufferString {
    /// Builds a `ZTBufferString` from raw pointers - the write-side counterpart to `raw_parts`, for
    /// callers constructing/repointing the buffer themselves (e.g. allocating via Rust's own
    /// allocator instead of vanilla's game heap).
    pub fn from_raw_parts(start_ptr: u32, end_ptr: u32, buffer_end_ptr: u32) -> Self {
        Self { start_ptr, end_ptr, buffer_end_ptr, _live: LiveMemory::default() }
    }

    /// The raw `(start_ptr, end_ptr, buffer_end_ptr)` triple, for callers that need to
    /// reconstruct/free the underlying buffer themselves.
    pub fn raw_parts(&self) -> (u32, u32, u32) {
        (self.start_ptr, self.end_ptr, self.buffer_end_ptr)
    }

    /// The string as the game holds it, not decoded.
    pub fn bytes(&self) -> Vec<u8> {
        get_bytes_from_memory_bounded(self.start_ptr, self.end_ptr, self.buffer_end_ptr)
    }
}

impl fmt::Display for ZTBufferString {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.copy_to_string())
    }
}

impl ZTString for ZTBufferString {
    fn len(&self) -> usize {
        (self.end_ptr - self.start_ptr) as usize
    }

    fn capacity(&self) -> usize {
        (self.buffer_end_ptr - self.start_ptr) as usize
    }

    fn replace(&self, new_string: String) -> anyhow::Result<()> {
        if new_string.len() + 1 > self.capacity() {
            Err(anyhow::anyhow!("New string is too long"))
        } else {
            let new_end_ptr = self.start_ptr + new_string.len() as u32;
            save_string_to_memory(self.start_ptr, &new_string);
            write_live!(self, end_ptr, new_end_ptr);
            Ok(())
        }
    }

    fn get_cstr(&self) -> &CStr {
        unsafe { CStr::from_ptr(self.start_ptr as *const c_char) }
    }

    fn copy_to_string(&self) -> String {
        get_string_from_memory_bounded(self.start_ptr, self.end_ptr, self.buffer_end_ptr)
    }
}

/// `#[repr(C)]`, embedded live inside vanilla memory (e.g. `bfresourcemgr.rs`'s directory name) - see
/// [`ZTBufferString`]'s doc comment for why it carries the [`LiveMemory`] marker unconditionally.
#[derive(Debug, Clone)]
#[repr(C)]
pub struct ZTBoundedString {
    start_ptr: u32,
    end_ptr: u32,
    pub _live: LiveMemory,
}

impl ZTString for ZTBoundedString {
    fn len(&self) -> usize {
        (self.end_ptr - self.start_ptr) as usize
    }

    fn capacity(&self) -> usize {
        self.len()
    }

    fn replace(&self, new_string: String) -> anyhow::Result<()> {
        if new_string.len() + 1 != self.capacity() {
            Err(anyhow::anyhow!("New string is too long"))
        } else {
            let new_end_ptr = self.start_ptr + new_string.len() as u32;
            save_string_to_memory(self.start_ptr, &new_string);
            write_live!(self, end_ptr, new_end_ptr);
            Ok(())
        }
    }

    fn get_cstr(&self) -> &CStr {
        unsafe { CStr::from_ptr(self.start_ptr as *const c_char) }
    }

    fn copy_to_string(&self) -> String {
        get_string_from_memory_bounded(self.start_ptr, self.end_ptr, self.end_ptr)
    }
}

impl fmt::Display for ZTBoundedString {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.copy_to_string())
    }
}

#[derive(Debug, Clone)]
#[repr(C)]
pub struct ZTStringPtr {
    ptr: *const c_char,
}

impl ZTString for ZTStringPtr {
    fn len(&self) -> usize {
        unsafe { CStr::from_ptr(self.ptr).to_bytes().len() }
    }

    fn capacity(&self) -> usize {
        self.len()
    }

    fn replace(&self, _new_string: String) -> anyhow::Result<()> {
        // TODO: We could probably implement this, by getting the current length of the string and making sure the new string is the exact same size? Or padding with spaces if smaller?
        Err(anyhow::anyhow!("Cannot replace string without bounds"))
    }

    fn get_cstr(&self) -> &CStr {
        unsafe { CStr::from_ptr(self.ptr) }
    }

    fn copy_to_string(&self) -> String {
        unsafe { CStr::from_ptr(self.ptr).to_string_lossy().into_owned() }
    }
}

impl fmt::Display for ZTStringPtr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.copy_to_string())
    }
}

impl From<CString> for ZTStringPtr {
    fn from(c_string: CString) -> Self {
        ZTStringPtr { ptr: c_string.into_raw() }
    }
}

#[derive(Debug)]
#[repr(C)]
pub struct ZTArray<T> {
    // ptr: *const T,
    start_ptr: u32,
    end_ptr: u32,
    buffer_end_ptr: u32,
    // Rust doesn't allow us to have a struct that is generic over T without referencing it,
    //  because we're just storing pointers to an array of type T we use PhantomData to tell the compiler that we're using T
    _marker: marker::PhantomData<T>,
    // _marker: marker::PhantomData<&'a T>,
}

impl<T> fmt::Display for ZTArray<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "ZTArray {{ start_ptr: {:#x}, end_ptr: {:#x}, buffer_end_ptr: {:#x} }} -> len({})",
            self.start_ptr,
            self.end_ptr,
            self.buffer_end_ptr,
            self.len()
        )
    }
}

impl<T> ZTArray<T> {
    /// Builds a `ZTArray<T>` from raw pointers - the write-side counterpart to `raw_parts`, for
    /// callers constructing/repointing the array themselves (e.g. allocating via Rust's own
    /// allocator instead of vanilla's game heap).
    pub fn from_raw_parts(start_ptr: u32, end_ptr: u32, buffer_end_ptr: u32) -> Self {
        Self { start_ptr, end_ptr, buffer_end_ptr, _marker: marker::PhantomData }
    }

    /// The raw `(start_ptr, end_ptr, buffer_end_ptr)` triple, for callers that need to
    /// reconstruct/free the underlying buffer themselves.
    ///
    /// Reads through [`get_from_memory`] rather than a plain `self.start_ptr` field access: this
    /// array's 3 words are live vanilla game memory that real, un-detoured vanilla code (or another
    /// call through [`Self::set_raw_parts`]) can change independent of anything Rust's aliasing model
    /// can see. `get_from_memory`'s volatile read is what keeps repeated calls from being treated as
    /// re-derivable from a single load and cached/CSE'd - see [`Self::set_raw_parts`]'s own doc
    /// comment for the write-side manifestation of the same hazard.
    pub fn raw_parts(&self) -> (u32, u32, u32) {
        let addr = self as *const Self as u32;
        (get_from_memory(addr), get_from_memory(addr + 4), get_from_memory(addr + 8))
    }

    /// Overwrites this array's own 3 live memory words in place (its own address, not a Rust-side
    /// copy - `#[repr(C)]` guarantees `start_ptr`/`end_ptr`/`buffer_end_ptr` sit at `+0x0`/`+0x4`/`+0x8`
    /// of `self`) - for callers reimplementing a real vanilla vector-growth method (e.g.
    /// `ZTHabitatMgr::addHabitat`) that must mutate a live `ZTArray` field embedded in a larger live
    /// game struct, which Rust's ownership model otherwise has no way to reach (the field is private,
    /// and the containing struct is usually only reachable through a shared `&self`).
    ///
    /// Must go through [`save_to_memory`], not a plain `ptr::write` through a pointer derived from
    /// `&self`: `&self` being a shared reference lets the optimizer assume the memory it points to is
    /// never mutated for the reference's lifetime, and in a release build this was observed to
    /// silently drop the write to `start_ptr` entirely (confirmed live: real vanilla code reading this
    /// same field via completely independent, un-detoured machine code kept reading `0` after this
    /// call, even though `end_ptr`/`buffer_end_ptr` read back correctly) while leaving the other two
    /// words - each a separate, independently-optimizable store - untouched by whatever eliminated the
    /// first. `save_to_memory`'s volatile write is never eliminated or reordered by the optimizer
    /// regardless of that aliasing assumption.
    pub fn set_raw_parts(&self, start_ptr: u32, end_ptr: u32, buffer_end_ptr: u32) {
        let addr = self as *const Self as u32;
        save_to_memory(addr, start_ptr);
        save_to_memory(addr + 4, end_ptr);
        save_to_memory(addr + 8, buffer_end_ptr);
    }

    pub fn len(&self) -> usize {
        let (start, end, _) = self.raw_parts();
        ((end - start) / 4) as usize
    }

    pub fn capacity(&self) -> usize {
        let (start, _, buffer_end) = self.raw_parts();
        ((buffer_end - start) / 4) as usize
    }

    pub fn get_ptr(&self, index: usize) -> u32 {
        let (start, _, _) = self.raw_parts();
        get_from_memory(start + (index * 4) as u32)
    }

    pub fn get(&self, index: usize) -> T {
        get_from_memory::<T>(self.get_ptr(index))
    }

    pub fn set(&self, index: usize, value: T) {
        save_to_memory(self.get_ptr(index), value);
    }

    pub fn get_vec(&self) -> Vec<T> {
        let mut vec = Vec::new();
        for i in 0..self.len() {
            vec.push(self.get(i));
        }
        vec
    }
}

pub trait Checkable {
    fn check(ptr: u32) -> anyhow::Result<()>;
}
