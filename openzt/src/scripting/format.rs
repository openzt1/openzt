//! Renders Lua values as console text. Tables are read raw, so no Lua code (metamethods included) runs.

use std::collections::HashSet;
use std::ffi::c_void;

use mlua::{Table, Value};

/// Bytes of text one chunk may produce before the rest is dropped.
pub const MAX_OUTPUT_BYTES: usize = 1 << 20;
/// Tables nested deeper than this are shown as `{...}`.
pub const MAX_DEPTH: usize = 8;
/// Sorting needs a table's entries all held at once, and each one occupies mlua's bounded reference stack.
pub const MAX_HELD_ENTRIES: usize = 100_000;
/// How much of a table, function or userdata key (and its value) takes part in ordering.
const SORT_TEXT_BYTES: usize = 256;

const TRUNCATED: &str = "... (output truncated)";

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
}

/// Writes the values separated by tabs, as `print` does.
pub fn write_values<'a>(out: &mut Output, values: impl IntoIterator<Item = &'a Value>) {
    let mut formatter = Formatter::default();
    for (index, value) in values.into_iter().enumerate() {
        if out.is_truncated() {
            return;
        }
        if index > 0 {
            out.push("\t");
        }
        formatter.write(out, value);
    }
}

#[derive(Default)]
struct Formatter {
    /// The tables currently being written, outermost first.
    open: Vec<*const c_void>,
    /// Entries held by the tables in `open`.
    held: usize,
    /// Tables already found too large, so that repeated references do not walk them again.
    too_large: HashSet<*const c_void>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Boolean(bool),
    Number(u64),
    String(Vec<u8>),
    Other(&'static str, String),
}

impl Formatter {
    fn write(&mut self, out: &mut Output, value: &Value) {
        match value {
            Value::Nil => out.push("nil"),
            Value::Boolean(b) => out.push(&b.to_string()),
            Value::Integer(i) => out.push(&i.to_string()),
            Value::Number(n) => out.push(&n.to_string()),
            Value::String(s) => {
                // Convert no more than can fit; the extra bytes keep a split character past the limit.
                let bytes = s.as_bytes();
                let shown = bytes.len().min(out.room().saturating_add(4));
                out.push(&String::from_utf8_lossy(&bytes[..shown]));
            }
            Value::Table(t) => self.write_table(out, t),
            Value::Vector(v) => out.push(&v.to_string()),
            Value::Buffer(b) => out.push(&format!("<buffer: {} bytes>", b.len())),
            Value::Function(_) => out.push("<function>"),
            Value::Thread(_) => out.push("<thread>"),
            Value::UserData(_) => out.push("<userdata>"),
            Value::LightUserData(_) => out.push("<lightuserdata>"),
            Value::Error(e) => out.push(&format!("<error: {e}>")),
            Value::Other(_) => out.push("<unknown>"),
        }
    }

    fn write_table(&mut self, out: &mut Output, table: &Table) {
        let pointer = table.to_pointer();
        if self.open.contains(&pointer) {
            return out.push("<cycle>");
        }
        if self.open.len() >= MAX_DEPTH {
            return out.push("{...}");
        }

        let room = MAX_HELD_ENTRIES - self.held;
        let mut entries = Vec::new();
        if !self.too_large.contains(&pointer) {
            entries.extend(table.pairs::<Value, Value>().flatten().take(room + 1));
        }
        if self.too_large.contains(&pointer) || entries.len() > room {
            self.too_large.insert(pointer);
            return out.push("{<too many entries>}");
        }

        let count = entries.len();
        self.held += count;
        self.open.push(pointer);

        let mut sorted: Vec<_> = entries.into_iter().map(|(key, value)| (self.sort_key(&key, &value), key, value)).collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));

        out.push("{");
        for (index, (_, key, value)) in sorted.iter().enumerate() {
            if out.is_truncated() {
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
            Value::String(s) => SortKey::String(s.as_bytes().to_vec()),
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
    use mlua::Lua;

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
    }

    #[test]
    fn huge_tables_are_not_held() {
        let table = format!("local big = table.create({}, 0) return {{big, big}}", MAX_HELD_ENTRIES + 1);
        assert_eq!(render(&table), "{1 = {<too many entries>}, 2 = {<too many entries>}}");
        let exact = format!("return table.create({}, 0)", MAX_HELD_ENTRIES - 1);
        assert!(render(&exact).starts_with("{1 = 0, 2 = 0, "));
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
