//! Psych 5.2.2's reading of a plain YAML scalar, as GitLab's YAML.safe_load sees it (VD28, D327).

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
    // Psych's `/\n/` branch: > 5 characters is the String (L1, T28), else Unsure (N1, D344).
    if text.contains('\n') {
        return if text.chars().count() <= 5 {
            Reading::Unsure
        } else {
            Reading::Same
        };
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
    if let Some(i) = sexagesimal_int(t) {
        // M1 (T28): past i128, Ruby's bignum prints another text (as `integer`).
        return Ruby::Text(i.map_or("a different integer".into(), |i| i.to_string()));
    }
    if let Some(f) = sexagesimal_float(t).or_else(|| float(t)) {
        return Ruby::Text(ruby_float(f));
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

/// /^[-+]?[0-9][0-9_]*(:[0-5]?[0-9]){1,2}$/; Σ to_i(part)·60^|e−2| (first part is hours: `1:20` = 4800).
/// Ruby to_i: optional sign, digits with single '_' separators, stops elsewhere.
/// `Some(None)`: the shape matches but the value overflows i128 (checked, M1).
fn sexagesimal_int(t: &str) -> Option<Option<i128>> {
    let (negative, hours, rest) = base60_split(t)?;
    let weights: &[i128] = if rest.len() == 1 { &[60] } else { &[60, 1] };
    // only the first part carries the sign (Ruby's to_i of "-1")
    let first = ruby_to_i(hours).checked_mul(3600);
    let mut total = if negative { first.map(|f| -f) } else { first };
    for (p, w) in rest.iter().zip(weights) {
        let part = p.parse::<i128>().ok()? * w;
        total = total.and_then(|t| t.checked_add(part));
    }
    Some(total)
}

/// The shared head of both base 60 patterns: sign, `[0-9][0-9_]*`, then one or two `:[0-5]?[0-9]` parts.
fn base60_split(t: &str) -> Option<(bool, &str, Vec<&str>)> {
    let mut parts = t.split(':');
    let first = parts.next()?;
    let digits = first.strip_prefix(['-', '+']).unwrap_or(first);
    if !digits.starts_with(|c: char| c.is_ascii_digit())
        || !digits.chars().all(|c| c.is_ascii_digit() || c == '_')
    {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    let shape_ok = (1..=2).contains(&rest.len()) && rest.iter().all(|p| minute_part(p));
    shape_ok.then(|| (first.starts_with('-'), digits, rest))
}

/// `[0-5]?[0-9]`
fn minute_part(p: &str) -> bool {
    matches!(p.as_bytes(), [b'0'..=b'9'] | [b'0'..=b'5', b'0'..=b'9'])
}

/// Ruby's String#to_i on unsigned text: digits, single '_' between digits, stops elsewhere (saturating).
fn ruby_to_i(s: &str) -> i128 {
    let mut acc: i128 = 0;
    let mut cs = s.chars().peekable();
    let mut prev_digit = false;
    while let Some(c) = cs.next() {
        match c.to_digit(10) {
            Some(d) => acc = acc.saturating_mul(10).saturating_add(d.into()),
            None if c == '_' && prev_digit && cs.peek().is_some_and(char::is_ascii_digit) => {}
            None => break,
        }
        prev_digit = c.is_ascii_digit();
    }
    acc
}

/// Same pattern with a final \.[0-9_]* part; to_f sum.
fn sexagesimal_float(t: &str) -> Option<f64> {
    let (head, frac) = t.split_once('.')?;
    if !frac.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    let (negative, hours, mut rest) = base60_split(head)?;
    let last = rest.pop()?;
    let tail: f64 = format!("{last}.{}", frac.replace('_', "")).parse().ok()?;
    let weights: &[f64] = if rest.is_empty() {
        &[60.0]
    } else {
        &[60.0, 1.0]
    };
    let first = ruby_to_i(hours) as f64 * 3600.0;
    let mut total = if negative { -first } else { first };
    for (p, w) in rest.iter().zip(weights) {
        total += p.parse::<f64>().ok()? * w;
    }
    total += tail * weights[rest.len()];
    Some(total)
}

/// /^(?:[-+]?([0-9][0-9_,]*)?\.[0-9]*([eE][-+][0-9]+)?)$/, not /^[-+]?\.$/;
/// delete ',' '_'; drop a '.' before e/E or at the end; parse::<f64>() (failure → None, §J).
fn float(t: &str) -> Option<f64> {
    let (sign, body) = match t.strip_prefix(['-', '+']) {
        Some(r) => (&t[..1], r),
        None => ("", t),
    };
    let int_len = if body.starts_with(|c: char| c.is_ascii_digit()) {
        body.find(|c: char| !(c.is_ascii_digit() || c == '_' || c == ','))
            .unwrap_or(body.len())
    } else {
        0
    };
    let (int, rest) = body.split_at(int_len);
    let rest = rest.strip_prefix('.')?;
    let frac_len = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (frac, exp) = rest.split_at(frac_len);
    let exp_ok = exp.is_empty()
        || exp
            .strip_prefix(['e', 'E'])
            .and_then(|e| e.strip_prefix(['-', '+']))
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()));
    if !exp_ok || (int.is_empty() && frac.is_empty() && exp.is_empty()) {
        return None;
    }
    let int: String = int.chars().filter(|c| !",_".contains(*c)).collect();
    let dot = if frac.is_empty() { "" } else { "." };
    format!("{sign}{int}{dot}{frac}{exp}").parse().ok()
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

/// Ruby's Float#to_s (numeric.c flo_to_s, L1): shortest digits and decpt = exponent + 1; fixed iff
/// 0 < decpt <= 15, or decpt < digits, or -4 < decpt <= 0; otherwise `d.de±XX`.
fn ruby_float(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let sci = format!("{:e}", f.abs());
    let (mantissa, exp) = sci.split_once('e').expect("{:e} has an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let decpt = exp.parse::<i32>().expect("exponent") + 1;
    let digs = digits.len() as i32;
    let body = if (0 < decpt && (decpt <= 15 || decpt < digs)) || (-4 < decpt && decpt <= 0) {
        if decpt <= 0 {
            format!("0.{}{digits}", "0".repeat((-decpt) as usize))
        } else if decpt >= digs {
            format!("{digits}{}.0", "0".repeat((decpt - digs) as usize))
        } else {
            format!(
                "{}.{}",
                &digits[..decpt as usize],
                &digits[decpt as usize..]
            )
        }
    } else {
        let x = decpt - 1;
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        format!(
            "{}.{rest}e{}{:02}",
            &digits[..1],
            if x < 0 { '-' } else { '+' },
            x.abs()
        )
    };
    if f < 0.0 { format!("-{body}") } else { body }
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
    fn psych_newline_long_is_string() {
        // L1 (T28): Psych's `/\n/` branch returns the String for > 5 characters.
        assert_eq!(read("2024-01-01\n10:00:00"), Reading::Same);
        assert_eq!(read(":abc\ndef"), Reading::Same);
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

    #[test]
    fn psych_base60() {
        for (t, r) in [
            ("1:20", "4800"),
            ("1:20:30", "4830"),
            ("12:30", "45000"),
            ("-1:30", "-1800"),
            ("10:00:00", "36000"),
        ] {
            assert_eq!(read(t), as_(r), "{t}");
        }
        for t in ["1:60", "1:2:3:4"] {
            assert_eq!(read(t), Reading::Same, "{t}");
        }
    }

    #[test]
    fn psych_base60_overflow() {
        // M1 (T28): 40 digits overflow i128; Ruby has bignums, so the text differs.
        let t = format!("{}:59", "9".repeat(40));
        assert_eq!(read(&t), as_("a different integer"));
        assert_eq!(read(&format!("-{t}")), as_("a different integer"));
    }

    #[test]
    fn psych_float_values() {
        for (t, v) in [
            ("1.20", 1.2),
            (".5", 0.5),
            ("+.5", 0.5),
            ("-.5", -0.5),
            ("1.", 1.0),
            ("1.0e+3", 1000.0),
            ("1.0e-3", 0.001),
            ("1_2.5", 12.5),
            ("1,2.5", 12.5),
        ] {
            assert_eq!(float(t), Some(v), "{t}");
        }
        for t in [
            "1.e5", "1e5", "1E5", "1.0e3", "0.1_0", ".", "+.", "-.", "1.2.0", "3.20.3", "1.2a",
            "1e", "12e",
        ] {
            assert_eq!(float(t), None, "{t}");
        }
    }

    #[test]
    fn psych_base60_float_value() {
        assert_eq!(sexagesimal_float("1:20.5"), Some(4830.0));
        assert_eq!(sexagesimal_float("1:2.5.5"), None);
    }

    #[test]
    fn psych_floats() {
        for t in [
            "1.2",
            "1.0",
            "0.0",
            "-0.0",
            "1.26",
            "20.04",
            "22.04",
            "0.0001",
            "0.30000000000000004",
            "1000000000000000.5",
            "1.5e+20",
            "1.e5",
            "1e5",
            "1E5",
            "1.0e3",
            "0.1_0",
            ".",
            "+.",
            "-.",
            "1.2.0",
            "0.1.2",
            "3.20.3",
            "1.2a",
            "1e",
            "12e",
        ] {
            assert_eq!(read(t), Reading::Same, "{t}");
        }
        for (t, r) in [
            ("1.20", "1.2"),
            ("0.10", "0.1"),
            ("3.20", "3.2"),
            (".5", "0.5"),
            ("+.5", "0.5"),
            ("-.5", "-0.5"),
            ("1.", "1.0"),
            ("1.0e+3", "1000.0"),
            ("1.0e-3", "0.001"),
            ("1_2.5", "12.5"),
            ("1,2.5", "12.5"),
            ("0.00001", "1.0e-05"),
            ("1000000000000000.0", "1.0e+15"),
            ("10000000000000000.0", "1.0e+16"),
            ("123456789.123456789", "123456789.12345679"),
        ] {
            assert_eq!(read(t), as_(r), "{t}");
        }
    }

    #[test]
    fn psych_base60_float() {
        assert_eq!(read("1:20.5"), as_("4830.0"));
    }

    #[test]
    fn ruby_float_format() {
        for (x, r) in [
            (1e14, "100000000000000.0"),
            (1234567890123456.0, "1.234567890123456e+15"),
            (0.00012, "0.00012"),
            (0.000099, "9.9e-05"),
            (100.0, "100.0"),
            (1.5e20, "1.5e+20"),
            (5e-324, "5.0e-324"),
            (1000000000000000.5, "1000000000000000.5"),
            (1e15, "1.0e+15"),
            (-2.5, "-2.5"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
            (f64::NAN, "NaN"),
        ] {
            assert_eq!(ruby_float(x), r, "{x:e}");
        }
    }
}
