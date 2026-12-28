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
