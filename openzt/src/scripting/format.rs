//! Renders Lua values as console text. Tables are read raw, so no Lua code (metamethods included) runs.

use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{Table, Value};

/// Bytes of text one chunk may produce before the rest is dropped.
pub const MAX_OUTPUT_BYTES: usize = 1 << 20;
/// Tables nested deeper than this are shown as `{...}`.
pub const MAX_DEPTH: usize = 8;
/// Sorting needs a table's entries all held at once, and each one occupies mlua's bounded reference stack.
pub const MAX_HELD_ENTRIES: usize = 100_000;
/// Table visits and entries one call may go through. Formatting runs on the game thread, outside the time budget.
pub const MAX_VISITED_ENTRIES: usize = 500_000;
/// Bytes of strings and error messages one call may copy.
pub const MAX_COPIED_BYTES: usize = 16 << 20;
/// How much of a table, function or userdata key (and its value) takes part in ordering.
const SORT_TEXT_BYTES: usize = 256;
/// A scan slower than this per entry was mostly empty slots, which the work limits do not count.
const SLOW_SCAN_PER_ENTRY: Duration = Duration::from_micros(2);

const TRUNCATED: &str = "... (output truncated)";
const TOO_MUCH_WORK: &str = "<too much to format>";

/// Text capped at a byte limit.
pub struct Output {
    text: String,
    limit: usize,
    truncated: bool,
}

impl Output {
    pub fn new(limit: usize) -> Self {
        Output { text: String::new(), limit, truncated: false }
    }

    pub fn push(&mut self, s: &str) {
        if self.truncated {
            return;
        }
        let mut end = s.len().min(self.room());
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.text.push_str(&s[..end]);
        self.truncated = end < s.len();
    }

    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    pub fn finish(mut self) -> String {
        if self.truncated {
            self.text.push_str(TRUNCATED);
        }
        self.text
    }

    fn room(&self) -> usize {
        self.limit - self.text.len()
    }

    /// Drops what was written after the first `length` bytes, none of which had been truncated.
    fn rewind(&mut self, length: usize) {
        self.text.truncate(length);
        self.truncated = false;
    }
}

/// The number as Luau's `tostring` writes it: the shortest digits that read back, in scientific notation below 1e-6
/// and from 1e21 up.
fn number_text(n: f64) -> String {
    if n.is_nan() {
        return "nan".to_string();
    }
    if n.is_infinite() || n == 0.0 {
        return n.to_string();
    }
    // Halfway between two shortest candidates, `{:e}` rounds up but Luau takes the even digit, as a precision does.
    let shortest = format!("{n:e}");
    let mantissa_length = shortest.trim_start_matches('-').find('e').expect("`{:e}` writes an exponent");
    let precision = mantissa_length.saturating_sub("d.".len());
    let nearest = format!("{n:.precision$e}");
    let scientific = if nearest.parse() == Ok(n) { nearest } else { shortest };

    let (mantissa, exponent) = scientific.split_once('e').expect("`{:e}` writes an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is a whole number");
    if !(-6..21).contains(&exponent) {
        return format!("{mantissa}e{exponent:+03}");
    }
    let sign = if n < 0.0 { "-" } else { "" };
    let digits = mantissa.trim_start_matches('-').replace('.', "");
    match usize::try_from(exponent + 1) {
        Ok(point @ 1..) if point < digits.len() => format!("{sign}{}.{}", &digits[..point], &digits[point..]),
        Ok(point @ 1..) => format!("{sign}{digits}{}", "0".repeat(point - digits.len())),
        _ => format!("{sign}0.{}{digits}", "0".repeat((-exponent - 1) as usize)),
    }
}

/// Writes the values separated by tabs, as `print` does. A table or error that takes the call past its work limits is
/// replaced as a whole, since what had been written of it depends on hash order.
pub fn write_values<'a>(out: &mut Output, values: impl IntoIterator<Item = &'a Value>) {
    let mut formatter = Formatter::default();
    for (index, value) in values.into_iter().enumerate() {
        if index > 0 {
            out.push("\t");
        }
        if out.is_truncated() {
            return;
        }
        let start = out.text.len();
        formatter.write(out, value);
        if formatter.is_exhausted() && matches!(value, Value::Table(_) | Value::Error(_)) {
            out.rewind(start);
            out.push(TOO_MUCH_WORK);
        }
    }
}

#[derive(Default)]
struct Formatter {
    /// The tables currently being written, outermost first.
    open: Vec<*const c_void>,
    /// Entries held by the tables in `open`.
    held: usize,
    /// Tables found to have more entries than this, so that repeated references do not walk them again.
    too_large: HashMap<*const c_void, usize>,
    /// Tables which were slow to scan.
    cache: HashMap<*const c_void, Rc<Scan>>,
    cached_entries: usize,
    /// Work done so far. It is counted the same whether or not the cache saved it, so that hash order cannot change
    /// whether a value is within the limits.
    visited: usize,
    copied: usize,
}

struct Scan {
    entries: Vec<(Value, Value)>,
    /// Bytes copied to read the entries.
    copied: usize,
}

/// Reading an error from a table copies its message.
fn bytes_copied_reading(value: &Value) -> usize {
    match value {
        Value::Error(e) => e.to_string().len(),
        _ => 0,
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Boolean(bool),
    Number(u64),
    String(Vec<u8>),
    Other(&'static str, String),
}

impl Formatter {
    fn is_exhausted(&self) -> bool {
        self.visited > MAX_VISITED_ENTRIES || self.copied > MAX_COPIED_BYTES
    }

    /// The table's entries, or `None` if it has more than `room` of them or the work ran out.
    fn scan(&mut self, table: &Table, room: usize) -> Option<Rc<Scan>> {
        let pointer = table.to_pointer();
        if let Some(scan) = self.cache.get(&pointer) {
            self.visited += 1 + scan.entries.len().min(room + 1);
            self.copied += scan.copied;
            return (scan.entries.len() <= room && !self.is_exhausted()).then(|| scan.clone());
        }
        if self.too_large.get(&pointer).is_some_and(|&more_than| room <= more_than) {
            self.visited += room + 2;
            return None;
        }

        let started = Instant::now();
        let mut scan = Scan { entries: Vec::new(), copied: 0 };
        self.visited += 1;
        for (key, value) in table.pairs::<Value, Value>().flatten() {
            let copied = bytes_copied_reading(&key) + bytes_copied_reading(&value);
            self.visited += 1;
            self.copied += copied;
            scan.copied += copied;
            if self.is_exhausted() {
                return None;
            }
            if scan.entries.len() == room {
                self.too_large.insert(pointer, room);
                return None;
            }
            scan.entries.push((key, value));
        }

        let count = scan.entries.len();
        let scan = Rc::new(scan);
        // The cap bounds the references the cache keeps alive.
        if started.elapsed() > SLOW_SCAN_PER_ENTRY * (count as u32 + 1) && self.cached_entries + count <= MAX_HELD_ENTRIES {
            self.cached_entries += count;
            self.cache.insert(pointer, scan.clone());
        }
        Some(scan)
    }

    fn write(&mut self, out: &mut Output, value: &Value) {
        match value {
            Value::Nil => out.push("nil"),
            Value::Boolean(b) => out.push(&b.to_string()),
            Value::Integer(i) => out.push(&i.to_string()),
            Value::Number(n) => out.push(&number_text(*n)),
            Value::String(s) => {
                // Convert no more than can fit; the extra bytes keep a split character past the limit.
                let bytes = s.as_bytes();
                let shown = bytes.len().min(out.room().saturating_add(4));
                self.copied += shown;
                out.push(&String::from_utf8_lossy(&bytes[..shown]));
            }
            Value::Table(t) => self.write_table(out, t),
            Value::Vector(v) => {
                let [x, y, z] = [v.x(), v.y(), v.z()].map(|component| number_text(component.into()));
                out.push(&format!("vector({x}, {y}, {z})"));
            }
            Value::Buffer(b) => out.push(&format!("<buffer: {} bytes>", b.len())),
            Value::Function(_) => out.push("<function>"),
            Value::Thread(_) => out.push("<thread>"),
            Value::UserData(_) => out.push("<userdata>"),
            Value::LightUserData(_) => out.push("<lightuserdata>"),
            Value::Error(e) => {
                let message = e.to_string();
                self.copied += message.len();
                out.push(&format!("<error: {message}>"));
            }
            Value::Other(_) => out.push("<unknown>"),
        }
    }

    fn write_table(&mut self, out: &mut Output, table: &Table) {
        if self.is_exhausted() || out.is_truncated() {
            return;
        }
        let pointer = table.to_pointer();
        if self.open.contains(&pointer) {
            return out.push("<cycle>");
        }
        if self.open.len() >= MAX_DEPTH {
            return out.push("{...}");
        }

        let Some(scan) = self.scan(table, MAX_HELD_ENTRIES - self.held) else {
            if !self.is_exhausted() {
                out.push("{<too many entries>}");
            }
            return;
        };

        let count = scan.entries.len();
        self.held += count;
        self.open.push(pointer);

        let mut sorted = Vec::with_capacity(count);
        for (key, value) in &scan.entries {
            let sort_key = self.sort_key(key, value);
            if self.is_exhausted() {
                break;
            }
            sorted.push((sort_key, key, value));
        }
        sorted.sort_by(|a, b| a.0.cmp(&b.0));

        out.push("{");
        for (index, (_, key, value)) in sorted.iter().enumerate() {
            if out.is_truncated() || self.is_exhausted() {
                break;
            }
            if index > 0 {
                out.push(", ");
            }
            self.write(out, key);
            out.push(" = ");
            self.write(out, value);
        }
        out.push("}");

        self.open.pop();
        self.held -= count;
    }

    fn sort_key(&mut self, key: &Value, value: &Value) -> SortKey {
        // Orders f64 bit patterns numerically.
        let number = |n: f64| {
            let bits = n.to_bits();
            SortKey::Number(if bits >> 63 == 1 { !bits } else { bits | 1 << 63 })
        };
        match key {
            Value::Boolean(b) => SortKey::Boolean(*b),
            Value::Integer(i) => number(*i as f64),
            Value::Number(n) => number(*n),
            Value::String(s) => {
                let bytes = s.as_bytes();
                self.copied += bytes.len();
                SortKey::String(if self.is_exhausted() { Vec::new() } else { bytes.to_vec() })
            }
            _ => {
                let mut text = Output::new(SORT_TEXT_BYTES);
                self.write(&mut text, key);
                self.write(&mut text, value);
                SortKey::Other(key.type_name(), text.finish())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mlua::{Lua, MultiValue};

    use super::*;

    fn render_capped(lua: &Lua, code: &str, limit: usize) -> String {
        let value: Value = lua.load(code).eval().unwrap();
        let mut out = Output::new(limit);
        write_values(&mut out, [&value]);
        out.finish()
    }

    fn render(code: &str) -> String {
        render_capped(&Lua::new(), code, MAX_OUTPUT_BYTES)
    }

    #[test]
    fn scalars() {
        assert_eq!(render("return nil"), "nil");
        assert_eq!(render("return true"), "true");
        assert_eq!(render("return -1.5"), "-1.5");
        assert_eq!(render("return 'two\\nlines'"), "two\nlines");
        assert_eq!(render("return 'bad\\255'"), "bad\u{fffd}");
        assert_eq!(render("return print"), "<function>");
        assert_eq!(render("return coroutine.create(print)"), "<thread>");
    }

    #[test]
    fn numbers_are_written_as_luau_writes_them() {
        let lua = Lua::new();
        let tostring: mlua::Function = lua.globals().get("tostring").unwrap();
        let mut bits: Vec<u64> = [0.0, 0.1, 1.5, 100.0, 1e-7, 1e-6, 1e20, 1e21, 1e300, f64::MAX, f64::INFINITY, f64::NAN]
            .map(f64::to_bits)
            .to_vec();
        // Every power of two, subnormals included, and every power of ten.
        bits.extend((0..52).map(|shift| 1u64 << shift));
        bits.extend((1..2047).map(|exponent| exponent << 52));
        bits.extend((-323..=308).map(|exponent| format!("1e{exponent}").parse::<f64>().unwrap().to_bits()));
        let mut random = 0x2545_f491_4f6c_dd1du64;
        bits.extend((0..50_000).map(|_| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random
        }));
        // Each with its neighbours and their negatives.
        for bits in bits.iter().flat_map(|&b| [b.wrapping_sub(1), b, b.wrapping_add(1)]) {
            for n in [f64::from_bits(bits), -f64::from_bits(bits)] {
                assert_eq!(number_text(n), tostring.call::<String>(n).unwrap(), "{:#018x}", n.to_bits());
            }
        }
        assert_eq!(render("return { 1e300, 0/0, -0.0, 100 }"), "{1 = 1e+300, 2 = nan, 3 = -0, 4 = 100}");
        assert_eq!(render("return vector.create(0.1, 1e30, -0/1)"), "vector(0.10000000149011612, 1.0000000150474662e+30, -0)");
    }

    #[test]
    fn luau_types() {
        assert_eq!(render("return vector.create(1, 2.5, -3)"), "vector(1, 2.5, -3)");
        assert_eq!(render("return buffer.create(16)"), "<buffer: 16 bytes>");
    }

    #[test]
    fn keys_are_ordered_by_type_then_value() {
        let table = "return { b = 1, a = 2, [10] = 3, [2] = 4, [-1] = 5, [-2.5] = 6, [true] = 7, [false] = 8 }";
        assert_eq!(render(table), "{false = 8, true = 7, -2.5 = 6, -1 = 5, 2 = 4, 10 = 3, a = 2, b = 1}");
    }

    #[test]
    fn insertion_order_does_not_show() {
        let forwards = "local t = {} for i = 1, 100 do t['k' .. i] = i end for i = 1, 20 do t[{ i }] = i end return t";
        let backwards = "local t = {} for i = 20, 1, -1 do t[{ i }] = i end for i = 100, 1, -1 do t['k' .. i] = i end return t";
        assert_eq!(render(forwards), render(backwards));
    }

    #[test]
    fn self_references_are_cycles() {
        assert_eq!(render("local t = {} t.me = t return t"), "{me = <cycle>}");
        assert_eq!(render("local t = {} t[t] = 1 return t"), "{<cycle> = 1}");
        assert_eq!(render("local a, b = {}, {} a.b = b b.a = a return a"), "{b = {a = <cycle>}}");
    }

    #[test]
    fn shared_tables_are_not_cycles() {
        assert_eq!(render("local t = {1} return {t, t}"), "{1 = {1 = 1}, 2 = {1 = 1}}");
    }

    #[test]
    fn metamethods_are_not_called() {
        let table = "return setmetatable({}, { __iter = error, __pairs = error, __tostring = error })";
        assert_eq!(render(table), "{}");
    }

    #[test]
    fn depth_is_capped() {
        let nested = render("local t = {} for i = 1, 100 do t = { t } end return t");
        assert_eq!(nested.matches("1 = ").count(), MAX_DEPTH);
        assert!(nested.contains("{...}"), "{nested}");
    }

    #[test]
    fn size_is_capped_on_a_character_boundary() {
        let lua = Lua::new();
        assert_eq!(render_capped(&lua, "return 'abc'", 3), "abc");
        assert_eq!(render_capped(&lua, "return 'ab\u{e9}'", 3), format!("ab{TRUNCATED}"));
        assert_eq!(render_capped(&lua, "return string.rep('x', 10000000)", 5), format!("xxxxx{TRUNCATED}"));
        let table = "local t = {} for i = 1, 1000 do t[i] = i end return t";
        assert_eq!(render_capped(&lua, table, 10), format!("{{1 = 1, 2 {TRUNCATED}"));
    }

    #[test]
    fn exponentially_shared_tables_stop_at_the_size_cap() {
        let lua = Lua::new();
        let table = "local t = {} for i = 1, 8 do local u = {} for j = 1, 100 do u[j] = t end t = u end return t";
        assert_eq!(render_capped(&lua, table, 1000).len(), 1000 + TRUNCATED.len());
        assert!(render_capped(&lua, table, MAX_OUTPUT_BYTES).ends_with(TRUNCATED));
    }

    #[test]
    fn huge_tables_are_not_held() {
        let table = format!("local big = table.create({}, 0) return {{big, big}}", MAX_HELD_ENTRIES + 1);
        assert_eq!(render(&table), "{1 = {<too many entries>}, 2 = {<too many entries>}}");
        let exact = format!("return table.create({}, 0)", MAX_HELD_ENTRIES - 1);
        assert!(render(&exact).starts_with("{1 = 0, 2 = 0, "));
    }

    /// Eight levels of ten table keys sharing the level below, which is 10^8 visits to format.
    const NESTED_TABLE_KEYS: &str =
        "local t = {} for level = 1, 8 do local u = {} for i = 1, 10 do u[{}] = t end t = u end return t";

    #[test]
    fn nested_table_keys_stop_at_the_work_limit() {
        assert_eq!(render(NESTED_TABLE_KEYS), TOO_MUCH_WORK);
    }

    #[test]
    fn many_table_keys_sharing_a_large_value_stop_at_the_work_limit() {
        let table = "local v = {} for i = 1, 4000 do v[i] = i end local t = {} for i = 1, 4000 do t[{}] = v end return t";
        assert_eq!(render(table), TOO_MUCH_WORK);
    }

    #[test]
    fn a_long_string_key_reached_many_times_stops_at_the_work_limit() {
        // Every sort key of `t` copies the long key out of `inner`.
        let table = "local inner = { [string.rep('k', 1000000)] = 1 } local t = {} for i = 1, 1000 do t[{}] = inner end return t";
        assert_eq!(render(table), TOO_MUCH_WORK);
    }

    #[test]
    fn large_errors_reached_many_times_stop_at_the_work_limit() {
        let lua = Lua::new();
        let error = Value::Error(Box::new(mlua::Error::runtime("x".repeat(1 << 20))));
        lua.globals().set("e", error).unwrap();
        let table = "local t = {} for i = 1, 1000 do t[i] = e end return t";
        assert_eq!(render_capped(&lua, table, MAX_OUTPUT_BYTES), TOO_MUCH_WORK);
    }

    #[test]
    fn the_marker_replaces_the_whole_value_and_the_limit_covers_the_call() {
        let lua = Lua::new();
        let chunk = format!("local big = (function() {NESTED_TABLE_KEYS} end)() return 1, big, 'two', {{}}, 3");
        let values: MultiValue = lua.load(chunk).eval().unwrap();
        let mut out = Output::new(MAX_OUTPUT_BYTES);
        write_values(&mut out, &values);
        assert_eq!(out.finish(), format!("1\t{TOO_MUCH_WORK}\ttwo\t{TOO_MUCH_WORK}\t3"));
    }

    #[test]
    fn repeated_references_within_the_limit_are_all_written() {
        let table = "local v = {} for i = 1, 100 do v[i] = i end local t = {} for i = 1, 100 do t[{}] = v end return t";
        assert_eq!(render(table).matches("100 = 100").count(), 100);
    }

    #[test]
    fn sparse_tables_reached_many_times_are_scanned_once() {
        let table = "local sparse = {} for i = 1, 200000 do sparse['k' .. i] = true end \
                     for k in pairs(sparse) do sparse[k] = nil end return table.create(50000, sparse)";
        let started = Instant::now();
        let rendered = render(table);
        assert!(rendered.starts_with("{1 = {}, 2 = {}, ") && rendered.ends_with("50000 = {}}"));
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    #[test]
    fn globals_table() {
        let lua = Lua::new();
        let first = render_capped(&lua, "return _G", MAX_OUTPUT_BYTES);
        assert!(first.contains("_G = <cycle>"), "{first}");
        assert!(first.contains("_VERSION = Luau"), "{first}");
        assert!(first.contains("print = <function>"), "{first}");
        assert!(first.len() < MAX_OUTPUT_BYTES);
        assert_eq!(render_capped(&lua, "return _G", MAX_OUTPUT_BYTES), first);
    }
}
