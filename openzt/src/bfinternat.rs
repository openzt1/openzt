//! The money text functions of `bfinternat`: `getMoneyText` (`0x0040eca1`), which formats a whole amount as the locale's
//! currency, and `setMoneyText` (`0x0040ed88`), which puts that text in a UI element.

use openzt_detour::generated::bfinternat::{GET_MONEY_TEXT_0, SET_MONEY_TEXT_0};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfuimgr::get_element,
    globals::get_module_base,
    util::{game_import, get_from_memory, low_byte_bool, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztui_panels::set_label_text,
};

/// The game's `CURRENCYFMTA`, whose `Grouping` `getMoneyText` zeroes for an ungrouped amount.
const CURRENCY_FORMAT_RVA: u32 = 0x0023_b3a8;
const CURRENCY_GROUPING: u32 = 0x8;
const LOCALE_RVA: u32 = 0x0023_806c;
/// The `"%d"` the amount is printed with first.
const AMOUNT_FORMAT_RVA: u32 = 0x0023_8094;
const WSPRINTF_IAT_RVA: u32 = 0x0062_d294 - 0x40_0000;
const GET_CURRENCY_FORMAT_IAT_RVA: u32 = 0x0062_d0a8 - 0x40_0000;
const BUFFER_BYTES: usize = 0x200;

type Wsprintf = unsafe extern "C" fn(*mut u8, u32, i32) -> i32;
type GetCurrencyFormat = unsafe extern "system" fn(u32, u32, *const u8, u32, *mut u8, i32) -> i32;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// `bfinternat::getMoneyText`: constructs the string at `out` over `value` formatted as currency, with the locale's digit
/// grouping only when `grouping`. The text is empty when the system refuses to format it, where vanilla reads an
/// unwritten buffer.
pub(crate) fn get_money_text(out: u32, value: i32, grouping: bool) {
    let mut digits = [0u8; BUFFER_BYTES];
    let mut text = [0u8; BUFFER_BYTES];
    unsafe { game_import::<Wsprintf>(WSPRINTF_IAT_RVA)(digits.as_mut_ptr(), base() + AMOUNT_FORMAT_RVA, value) };

    let grouping_at = base() + CURRENCY_FORMAT_RVA + CURRENCY_GROUPING;
    let saved: u32 = get_from_memory(grouping_at);
    if !grouping {
        save_to_memory(grouping_at, 0u32);
    }
    unsafe {
        game_import::<GetCurrencyFormat>(GET_CURRENCY_FORMAT_IAT_RVA)(
            get_from_memory(base() + LOCALE_RVA),
            0,
            digits.as_ptr(),
            base() + CURRENCY_FORMAT_RVA,
            text.as_mut_ptr(),
            BUFFER_BYTES as i32,
        )
    };
    if !grouping {
        save_to_memory(grouping_at, saved);
    }

    let length = text.iter().position(|&byte| byte == 0).unwrap_or(0) as u32;
    let first = text.as_ptr() as u32;
    vanilla_string::construct_range(out, first, first + length);
}

/// [`get_money_text`] as an owned string.
pub(crate) fn money_text(value: i32, grouping: bool) -> VanillaString {
    let mut out = VanillaString::rvo_target();
    get_money_text(std::ptr::from_mut(&mut out) as u32, value, grouping);
    out
}

/// `bfinternat::setMoneyText`: hands the element `id` a copy of the money text for `value`.
pub(crate) fn set_money_text(id: i32, value: i32, grouping: bool) {
    let text = money_text(value, grouping);
    let element = get_element(id);
    if element != 0 {
        set_label_text(element, text.as_ptr() as u32);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_MONEY_TEXT_0)]
    unsafe extern "cdecl" fn get_money_text_detour(out: *const u32, value: u32, grouping: i8) -> *const u32 {
        get_money_text(out as u32, value as i32, low_byte_bool(grouping as u32));
        out
    }

    /// The `f32` in the signature is the integer amount's bits.
    #[detour(SET_MONEY_TEXT_0)]
    unsafe extern "cdecl" fn set_money_text_detour(id: i32, value: f32, grouping: i8) {
        set_money_text(id, value.to_bits() as i32, low_byte_bool(grouping as u32));
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfinternat detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
