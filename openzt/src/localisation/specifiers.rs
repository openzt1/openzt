//! The `%` specifiers of the strings the game formats.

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

/// One argument of a `BFApp::buildString` call.
#[derive(Debug, Clone, Copy)]
pub(crate) enum BuildArg {
    Int(i32),
    /// The address of a NUL-terminated string.
    Text(u32),
}

impl BuildArg {
    pub(crate) fn word(self) -> u32 {
        match self {
            BuildArg::Int(value) => value as u32,
            BuildArg::Text(address) => address,
        }
    }
}

/// The letters (`d`, `m`, `r` or `s`) with which `BFApp::buildString` reads arguments for `format`, in the order it
/// reads them. It is not `printf`: `%1d` to `%9s` take theirs first, in digit order and once per digit, then each `%d`,
/// `%m`, `%r` and `%s` takes the next. Any other character after a `%` is copied out. `Err` if it would run past the
/// end of the string.
fn build_string_reads(format: &[u8]) -> Result<Vec<u8>, &'static str> {
    let at = |index: usize| format.get(index).copied().unwrap_or(0);
    let next_percent = |from: usize| format.get(from..)?.iter().position(|&byte| byte == b'%').map(|found| from + found);
    let reads_argument = |letter: u8| matches!(letter, b'd' | b'm' | b'r' | b's');

    // Its first pass reads the digit after every `%`, the second of `%%` included.
    let mut numbered = [0u8; 10];
    let mut position = 0;
    while let Some(percent) = next_percent(position) {
        position = percent + 1;
        if let digit @ b'1'..=b'9' = at(percent + 1) {
            numbered[usize::from(digit - b'0')] = at(percent + 2);
            position += 1;
        }
    }
    let mut reads: Vec<u8> = numbered.into_iter().filter(|&letter| reads_argument(letter)).collect();

    position = 0;
    while let Some(percent) = next_percent(position) {
        match at(percent + 1) {
            0 => return Err("a `%` at its end runs past the string"),
            b'1'..=b'9' if at(percent + 2) == 0 => return Err("a `%` and a digit at its end run past the string"),
            b'1'..=b'9' => position = percent + 3,
            letter => {
                if reads_argument(letter) {
                    reads.push(letter);
                }
                position = percent + 2;
            }
        }
    }
    Ok(reads)
}

/// Why `BFApp::buildString` can't format `format` (the game's bytes, without the NUL) with `args`, if it can't.
pub(crate) fn build_string_problem(format: &[u8], args: &[BuildArg]) -> Option<String> {
    let reads = match build_string_reads(format) {
        Ok(reads) => reads,
        Err(problem) => return Some(problem.to_string()),
    };
    if reads.len() > args.len() {
        return Some(format!("its specifiers take {} arguments, the game passes {}", reads.len(), args.len()));
    }
    reads.iter().zip(args).find_map(|(&letter, arg)| match (letter, arg) {
        (b's', BuildArg::Int(_)) => Some("`%s` would read a number as a string".to_string()),
        (b'd' | b'm' | b'r', BuildArg::Text(_)) => Some(format!("`%{}` would read a string as a number", letter as char)),
        _ => None,
    })
}

/// Whether `BFApp::buildString` formats `format` with exactly one string.
pub(crate) fn takes_one_string_in_build_string(format: &str) -> bool {
    build_string_reads(format.as_bytes()).is_ok_and(|reads| reads == b"s")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fill() {
        let filled = |format: &str, values: &[&str]| {
            let values: Vec<&[u8]> = values.iter().map(|value| value.as_bytes()).collect();
            String::from_utf8(fill(format.as_bytes(), &values)).unwrap()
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
    fn test_build_string_reads() {
        let reads = |format: &str| build_string_reads(format.as_bytes()).map(|reads| String::from_utf8(reads).unwrap());
        for (format, expected) in [
            ("", ""),
            ("100%% sure", ""),
            ("%s has %d cubs worth %m, see %r", "sdmr"),
            // Numbered ones are read first, in digit order, wherever they are written.
            ("%d %2s %1r", "rsd"),
            ("%5s", "s"),
            ("%1s and %1s", "s"),
            // The last letter written for a digit is the one read.
            ("%1s and %1d", "d"),
            // Read by the first pass, though `%%` prints a percent sign.
            ("%%2s", "s"),
            // Anything else is copied out.
            ("%-5s %.2f %n %é% s", ""),
            ("%1x %1% s", ""),
        ] {
            assert_eq!(reads(format).as_deref(), Ok(expected), "{format}");
        }
        for format in ["50%", "%s %", "%1", "Meat %9", "%%2s %"] {
            assert!(reads(format).is_err(), "{format}");
        }
    }

    #[test]
    fn test_build_string_problem() {
        let (number, text) = (BuildArg::Int(3), BuildArg::Text(0x1000));
        let problem = |format: &str, args: &[BuildArg]| build_string_problem(format.as_bytes(), args);
        for (format, args) in [
            ("no specifiers", &[][..]),
            ("%d of %m at %r", &[number, number, number]),
            ("%d", &[number, number, number]),
            ("%2d %1r", &[number, number]),
            ("Meat %s", &[text]),
        ] {
            assert_eq!(problem(format, args), None, "{format}");
        }
        for (format, args) in [
            ("%s", &[][..]),
            ("%d %d", &[number]),
            ("%s", &[number]),
            ("%d %s", &[number, number, number]),
            ("%d", &[text]),
            ("%m", &[text]),
            ("%r", &[text]),
            ("%s %s", &[text]),
            ("%1s %s", &[text]),
            ("50%", &[number]),
        ] {
            assert!(problem(format, args).is_some(), "{format}");
        }
    }

    #[test]
    fn test_build_string_takes_one_string() {
        for format in ["Meat %s", "%s", "%1s and %1s", "%5s", "100%% %s", "é%sé"] {
            assert!(takes_one_string_in_build_string(format), "{format}");
        }
        for format in ["Meat", "%s %s", "%s %1s", "%d", "%%2s %s", "%s %", "%-s", "%1d", "%%"] {
            assert!(!takes_one_string_in_build_string(format), "{format}");
        }
    }
}
