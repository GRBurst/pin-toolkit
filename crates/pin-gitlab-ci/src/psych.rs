//! Psych 5.2.2's reading of a plain YAML scalar, as GitLab's YAML.safe_load sees it (VD28, D327).
#![cfg_attr(not(test), allow(dead_code))] // build-up: V1c.T24

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Same,
    As(String),
    Rejected(&'static str),
    Unsure,
}

/// The Ruby side: a String, the `to_s` of a non-String, or a class safe_load refuses.
enum Ruby {
    Str,
    Text(String),
    Rejected(&'static str),
}

pub(crate) fn read(text: &str) -> Reading {
    if text.contains('\n') && text.chars().count() <= 5 {
        return Reading::Unsure; // N1, D344
    }
    match ruby(text) {
        Ruby::Str => Reading::Same,
        Ruby::Text(t) if t == text => Reading::Same,
        Ruby::Text(t) => Reading::As(t),
        Ruby::Rejected(w) => Reading::Rejected(w),
    }
}

/// Psych's branch order (tokenize, strict_integer false).
fn ruby(t: &str) -> Ruby {
    if t.is_empty() {
        return Ruby::Rejected("null"); // unreachable: null scalars never get here
    }
    if alpha_start(t) {
        return word(t);
    }
    if time(t) {
        return Ruby::Rejected("time");
    }
    if date(t) {
        return Ruby::Rejected("date");
    }
    if let Some(s) = special(t) {
        return Ruby::Text(s.into());
    }
    if t.len() > 1 && t.starts_with(':') {
        return Ruby::Text(symbol(t));
    }
    if let Some(i) = integer(t) {
        return Ruby::Text(i);
    }
    Ruby::Str
}

/// /^[^\d.:-]?[[:alpha:]_\s!@#$%\^&*(){}<>|\/\\~;=]+/ (prefix match). \s is ASCII.
fn alpha_start(t: &str) -> bool {
    let class = |c: char| c.is_alphabetic() || " \t\r\n\x0b\x0c_!@#$%^&*(){}<>|/\\~;=".contains(c);
    let mut cs = t.chars();
    match (cs.next(), cs.next()) {
        (Some(a), _) if class(a) => true,
        (Some(a), Some(b)) => !(a.is_ascii_digit() || ".:-".contains(a)) && class(b),
        _ => false,
    }
}

/// > 5 chars or not [ytonf~]-initial → String; ~/null → nil (rejected); yes|true|on, no|false|off.
fn word(t: &str) -> Ruby {
    if t.chars().count() > 5
        || !t.starts_with(['y', 'Y', 't', 'T', 'o', 'O', 'n', 'N', 'f', 'F', '~'])
    {
        return Ruby::Str;
    }
    match t.to_ascii_lowercase().as_str() {
        "~" | "null" => Ruby::Rejected("null"),
        "yes" | "true" | "on" => Ruby::Text("true".into()),
        "no" | "false" | "off" => Ruby::Text("false".into()),
        _ => Ruby::Str,
    }
}

/// /^\+?\.inf$/i, /^-\.inf$/i, /^\.nan$/i.
fn special(t: &str) -> Option<&'static str> {
    match t.to_ascii_lowercase().as_str() {
        ".inf" | "+.inf" => Some("Infinity"),
        "-.inf" => Some("-Infinity"),
        ".nan" => Some("NaN"),
        _ => None,
    }
}

/// `:"x"` / `:'x'` → inner up to the last matching quote; else drop the first ':' only (`:a:b` → `a:b`).
fn symbol(t: &str) -> String {
    let rest = &t[1..];
    let quote = rest.chars().next().filter(|q| matches!(q, '"' | '\''));
    let inner = quote.and_then(|q| rest[1..].rfind(q).map(|end| &rest[1..1 + end]));
    let sym = inner.unwrap_or(rest);
    inner
        .map_or(sym, |i| i.strip_prefix(':').unwrap_or(i))
        .into()
}

/// /^\d{4}-(?:1[012]|0\d|\d)-(?:[12]\d|3[01]|0\d|\d)$/: month 2 digits ≤ 12 or 1 digit (`00` matches `0\d`, L2); day 2 digits ≤ 31 or 1 digit.
fn date(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() < 8 || !b[..4].iter().all(u8::is_ascii_digit) || b[4] != b'-' {
        return false;
    }
    let Some((month, day)) = t[5..].split_once('-') else {
        return false;
    };
    let digits = |p: &str| p.bytes().all(|c| c.is_ascii_digit());
    let month_ok = match month.as_bytes() {
        [_] => digits(month),
        [b'1', b'0'..=b'2'] | [b'0', b'0'..=b'9'] => true,
        _ => false,
    };
    let day_ok = match day.as_bytes() {
        [_] => digits(day),
        [b'1'..=b'2', b'0'..=b'9'] | [b'3', b'0'..=b'1'] | [b'0', b'0'..=b'9'] => true,
        _ => false,
    };
    month_ok && day_ok
}

/// /^-?\d{4}-\d{1,2}-\d{1,2}(?:[Tt]|\s+)\d{1,2}:\d\d:\d\d(?:\.\d*)?(?:\s*(?:Z|[-+]\d{1,2}:?(?:\d\d)?))?$/;
/// the zone tries 2 then 1 hour digits (regex backtracking).
fn time(t: &str) -> bool {
    time_match(t).is_some()
}

fn time_match(t: &str) -> Option<()> {
    let s = t.strip_prefix('-').unwrap_or(t);
    let s = eat_digits(s, 4, 4)?.strip_prefix('-')?;
    let s = eat_digits(s, 1, 2)?;
    let s = s.strip_prefix('-').and_then(|s| eat_digits(s, 1, 2))?;
    let s = if let Some(r) = s.strip_prefix(['T', 't']) {
        r
    } else {
        let r = s.trim_start_matches(is_space);
        (r.len() < s.len()).then_some(r)?
    };
    let s = eat_digits(s, 1, 2)?.strip_prefix(':')?;
    let s = eat_digits(s, 2, 2)?.strip_prefix(':')?;
    let s = eat_digits(s, 2, 2)?;
    let s = s
        .strip_prefix('.')
        .map_or(s, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
    let zone = s.trim_start_matches(is_space);
    if s.is_empty() || zone == "Z" {
        return Some(());
    }
    let hours = zone.strip_prefix(['+', '-'])?;
    // hour digits: 2 first, then 1 (regex backtracking)
    [2, 1]
        .into_iter()
        .any(|h| eat_digits(hours, h, h).is_some_and(zone_tail))
        .then_some(())
}

/// After the hour digits: `:?(\d\d)?` to the end.
fn zone_tail(r: &str) -> bool {
    let r = r.strip_prefix(':').unwrap_or(r);
    r.is_empty() || (r.len() == 2 && r.bytes().all(|c| c.is_ascii_digit()))
}

/// `\d{min,max}`, greedy and without backtracking (a following literal fails on a leftover digit).
fn eat_digits(s: &str, min: usize, max: usize) -> Option<&str> {
    let lead = s.bytes().take_while(u8::is_ascii_digit).count();
    (lead >= min).then(|| &s[lead.min(max)..])
}

/// Ruby's `\s` (ASCII).
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// Legacy integer: [-+]?0b[_,]*[01][01_,]* | [-+]?0[_,]*[0-7][0-7_,]* | [-+]?(0|[1-9]([0-9]|,[0-9]|_[0-9])*)
/// | [-+]?0x[_,]*[0-9a-fA-F][0-9a-fA-F_,]*; delete ',' '_'; decimal → text ('+' dropped, "-0" → "0");
/// other bases → checked u128 (overflow → "a different integer").
fn integer(t: &str) -> Option<String> {
    let (neg, body) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let prefixed = |p: &str, set: &str| body.strip_prefix(p).filter(|r| separated(r, set));
    let (radix, digits) = if let Some(r) = prefixed("0b", "01") {
        (2, r)
    } else if let Some(r) = prefixed("0", "01234567") {
        (8, r)
    } else if decimal(body) {
        (10, body)
    } else if let Some(r) = prefixed("0x", "0123456789abcdefABCDEF") {
        (16, r)
    } else {
        return None;
    };
    let clean: String = digits.chars().filter(|c| !",_".contains(*c)).collect();
    if radix == 10 {
        return Some(if neg && clean != "0" {
            format!("-{clean}")
        } else {
            clean
        });
    }
    Some(match u128::from_str_radix(&clean, radix) {
        Ok(0) => "0".into(),
        Ok(v) if neg => format!("-{v}"),
        Ok(v) => v.to_string(),
        Err(_) => "a different integer".into(),
    })
}

/// `[_,]*[set][set_,]*`: only `set` and `_,`, with at least one `set` char.
fn separated(r: &str, set: &str) -> bool {
    r.chars().all(|c| set.contains(c) || c == '_' || c == ',') && r.chars().any(|c| set.contains(c))
}

/// `0|[1-9]([0-9]|,[0-9]|_[0-9])*`
fn decimal(b: &str) -> bool {
    let Some(rest) = b.strip_prefix(|c: char| ('1'..='9').contains(&c)) else {
        return b == "0";
    };
    let mut cs = rest.chars();
    while let Some(c) = cs.next() {
        if !(c.is_ascii_digit()
            || (",_".contains(c) && cs.next().is_some_and(|d| d.is_ascii_digit())))
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn as_(s: &str) -> Reading {
        Reading::As(s.into())
    }

    #[test]
    fn psych_words() {
        for t in [
            "true",
            "false",
            "y",
            "n",
            "Y",
            "N",
            "abc",
            "latest",
            "v1.2",
            "1.2-alpine",
            "a1b2c3",
            "yesno1",
            "1 2",
        ] {
            assert_eq!(read(t), Reading::Same, "{t}");
        }
        for t in [
            "True", "TRUE", "tRuE", "yes", "Yes", "YES", "on", "On", "ON",
        ] {
            assert_eq!(read(t), as_("true"), "{t}");
        }
        for t in ["False", "FALSE", "no", "No", "off", "Off"] {
            assert_eq!(read(t), as_("false"), "{t}");
        }
        assert_eq!(read("nUlL"), Reading::Rejected("null"));
    }

    #[test]
    fn psych_specials() {
        for t in [".inf", "+.inf", ".Inf", ".INF"] {
            assert_eq!(read(t), as_("Infinity"), "{t}");
        }
        assert_eq!(read("-.inf"), as_("-Infinity"));
        for t in [".nan", ".NaN", ".NAN"] {
            assert_eq!(read(t), as_("NaN"), "{t}");
        }
    }

    #[test]
    fn psych_symbols() {
        assert_eq!(read(":sym"), as_("sym"));
        assert_eq!(read(":1"), as_("1"));
        assert_eq!(read(":a:b"), as_("a:b"));
        assert_eq!(read(":\"x y\""), as_("x y"));
        assert_eq!(read(":"), Reading::Same);
    }

    #[test]
    fn psych_newline_unsure() {
        // plan T3b writes "on\n\non", which has 6 characters: the rule (<= 5) gives Same there
        assert_eq!(read("on\non"), Reading::Unsure);
        assert_eq!(read("1\n2"), Reading::Unsure);
        assert_eq!(read("on\n\non"), Reading::Same);
        assert_eq!(read("a long line\nwith text"), Reading::Same);
    }

    #[test]
    fn psych_dates() {
        for t in ["2024-01-01", "2024-1-1", "2024-02-30", "2024-00-00"] {
            assert_eq!(read(t), Reading::Rejected("date"), "{t}");
        }
        for t in ["2024-13-01", "2024-01-32", "24-01-01"] {
            assert_eq!(read(t), Reading::Same, "{t}");
        }
    }

    #[test]
    fn psych_times() {
        for t in [
            "2024-01-01T10:00:00Z",
            "2024-01-01t10:00:00",
            "-2024-01-01T10:00:00",
            "2024-01-01 10:00:00.5 +05:30",
            "2024-01-01 10:00:00 +530",
        ] {
            assert_eq!(read(t), Reading::Rejected("time"), "{t}");
        }
        assert_eq!(read("2024-01-01T10:00"), Reading::Same);
    }

    #[test]
    fn psych_integers() {
        for t in [
            "1",
            "0",
            "-1",
            "123456789012345678901234567890",
            "08",
            "09",
            "0b",
            "0x",
            "0xg",
            "0o10",
            "1__0",
            "_1",
            "1_",
        ] {
            assert_eq!(read(t), Reading::Same, "{t}");
        }
        for (t, r) in [
            ("+1", "1"),
            ("-0", "0"),
            ("01", "1"),
            ("007", "7"),
            ("010", "8"),
            ("0777", "511"),
            ("0b101", "5"),
            ("0b1_0", "2"),
            ("0x1F", "31"),
            ("-010", "-8"),
            ("-0x1F", "-31"),
            ("+0b1", "1"),
            ("1_000", "1000"),
            ("1,000", "1000"),
        ] {
            assert_eq!(read(t), as_(r), "{t}");
        }
        let huge = format!("0x{}", "f".repeat(40));
        assert_eq!(read(&huge), as_("a different integer"));
    }
}
