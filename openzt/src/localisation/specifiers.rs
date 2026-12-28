//! The `%` specifiers of a string the game passes to `sprintf`.

/// What one specifier takes from `sprintf`'s arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Argument {
    Int,
    Int64,
    Char,
    WideChar,
    Float,
    String,
    WideString,
    Pointer,
}

/// The arguments `format` takes, in order. `Err` holds the first `%` sequence that is not a specifier, `%n` included.
pub(crate) fn arguments(format: &str) -> Result<Vec<Argument>, String> {
    let mut found = Vec::new();
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        let sequence = &rest[start..];
        let mut after = &sequence[1..];
        if let Some(literal) = after.strip_prefix('%') {
            rest = literal;
            continue;
        }

        after = after.trim_start_matches(['-', '+', ' ', '#', '0']);
        // Width, then precision; a `*` takes its number from the arguments.
        for prefix in ["", "."] {
            let Some(number) = after.strip_prefix(prefix) else { continue };
            after = match number.strip_prefix('*') {
                Some(star) => {
                    found.push(Argument::Int);
                    star
                }
                None => number.trim_start_matches(|c: char| c.is_ascii_digit()),
            };
        }

        let size = ["I64", "I32", "ll", "hh", "I", "h", "l", "L", "j", "z", "t", "w"].into_iter().find(|size| after.starts_with(size)).unwrap_or("");
        after = &after[size.len()..];
        let wide = matches!(size, "l" | "w");

        let mut characters = after.chars();
        found.push(match characters.next() {
            Some('d' | 'i' | 'u' | 'o' | 'x' | 'X') if matches!(size, "ll" | "I64" | "j") => Argument::Int64,
            Some('d' | 'i' | 'u' | 'o' | 'x' | 'X') => Argument::Int,
            Some('e' | 'E' | 'f' | 'F' | 'g' | 'G' | 'a' | 'A') => Argument::Float,
            Some('c') if wide => Argument::WideChar,
            Some('c') => Argument::Char,
            Some('C') if size == "h" => Argument::Char,
            Some('C') => Argument::WideChar,
            Some('s') if wide => Argument::WideString,
            Some('s') => Argument::String,
            Some('S') if size == "h" => Argument::String,
            Some('S') => Argument::WideString,
            Some('p') => Argument::Pointer,
            _ => {
                let end = sequence.len() - characters.as_str().len();
                return Err(sequence[..end].to_string());
            }
        });
        rest = characters.as_str();
    }
    Ok(found)
}

/// `format` in the game's bytes with each `%s` replaced by the next of `values` and each `%%` by `%`, as `sprintf` fills
/// it. Anything else, `%s` beyond the values included, stays. Without values the game doesn't format the string, so it
/// is returned as it is.
pub(crate) fn fill(format: &[u8], values: &[&[u8]]) -> Vec<u8> {
    if values.is_empty() {
        return format.to_vec();
    }
    let mut values = values.iter();
    let mut filled = Vec::with_capacity(format.len());
    let mut rest = format;
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        if byte == b'%' {
            match after.first() {
                Some(b'%') => rest = &after[1..],
                Some(b's') => {
                    if let Some(value) = values.next() {
                        filled.extend_from_slice(value);
                        rest = &after[1..];
                        continue;
                    }
                }
                _ => {}
            }
        }
        filled.push(byte);
    }
    filled
}

/// Whether `BFApp::buildString` formats `format` with exactly one string. It is not `printf`: `%s` takes the next
/// argument and `%1s` the first, any other digit reads an argument that wasn't passed, `%%` is a percent sign, and a
/// `%` at the end runs past the string.
pub(crate) fn takes_one_string_in_build_string(format: &str) -> bool {
    // Its first pass reads the digit after every `%`, the second of `%%` included.
    if format.as_bytes().windows(2).any(|pair| pair[0] == b'%' && matches!(pair[1], b'2'..=b'9')) {
        return false;
    }
    let (mut next, mut first) = (0, 0);
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let length = if after.starts_with('%') {
            1
        } else if after.starts_with('s') {
            next += 1;
            1
        } else if after.starts_with("1s") {
            first += 1;
            2
        } else {
            return false;
        };
        rest = &after[length..];
    }
    (next == 1 && first == 0) || (next == 0 && first > 0)
}

#[cfg(test)]
mod tests {
    use super::{Argument::*, *};

    #[test]
    fn test_arguments() {
        assert_eq!(arguments("no specifiers, 100%% sure"), Ok(vec![]));
        assert_eq!(arguments("%s has %d cubs"), Ok(vec![String, Int]));
        assert_eq!(arguments("%-10.3s|%+05i|%.2f|%lu|%I64d|%c"), Ok(vec![String, Int, Float, Int, Int64, Char]));
        assert_eq!(arguments("%*.*f"), Ok(vec![Int, Int, Float]));
        assert_eq!(arguments("%ls %S %hs"), Ok(vec![WideString, WideString, String]));
        assert_eq!(arguments("%%s"), Ok(vec![]));
        assert_eq!(arguments("é%sé"), Ok(vec![String]));
    }

    #[test]
    fn test_fill() {
        let filled = |format: &str, values: &[&str]| {
            let values: Vec<&[u8]> = values.iter().map(|value| value.as_bytes()).collect();
            std::string::String::from_utf8(fill(format.as_bytes(), &values)).unwrap()
        };
        assert_eq!(filled("Caught a %s!", &["Zebra"]), "Caught a Zebra!");
        assert_eq!(filled("%s can't reach %s", &["Ann", "Bo"]), "Ann can't reach Bo");
        assert_eq!(filled("%s and %s", &["X"]), "X and %s");
        assert_eq!(filled("100%% %s", &["sure"]), "100% sure");
        assert_eq!(filled("%%s %s", &["a"]), "%s a");
        assert_eq!(filled("%s", &["%s"]), "%s");
        assert_eq!(filled("%d %s %", &["a"]), "%d a %");
        assert_eq!(filled("no specifier", &["a"]), "no specifier");
        assert_eq!(filled("100%% %s", &[]), "100%% %s");
        // Bytes that aren't UTF-8 pass through.
        assert_eq!(fill(b"caf\xe9 %s", &[b"\xfc"]), b"caf\xe9 \xfc");
    }

    #[test]
    fn test_build_string_takes_one_string() {
        for format in ["Meat %s", "%s", "%1s and %1s", "100%% %s", "é%sé"] {
            assert!(takes_one_string_in_build_string(format), "{format}");
        }
        for format in ["Meat", "%s %s", "%s %1s", "%d", "%5s", "%2s", "%%2s %s", "%s %", "%s %é", "%-s", "%1d", "%%"] {
            assert!(!takes_one_string_in_build_string(format), "{format}");
        }
    }

    #[test]
    fn test_a_space_is_a_flag() {
        assert_eq!(arguments("100% sure"), Ok(vec![String]));
    }

    #[test]
    fn test_bad_specifiers() {
        assert_eq!(arguments("50%"), Err("%".into()));
        assert_eq!(arguments("%y"), Err("%y".into()));
        assert_eq!(arguments("%s %n"), Err("%n".into()));
        assert_eq!(arguments("%é"), Err("%é".into()));
        assert_eq!(arguments("%-5."), Err("%-5.".into()));
    }
}
