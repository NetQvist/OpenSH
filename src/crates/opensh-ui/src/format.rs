//! Runtime text of the menu strings: printf-style placeholders and line breaks
//! (`notes/formats/menu-ini/items.md`, "Text at run time").
//!
//! The string tables hold templates such as `Realism %d%%` or `%s||%s`; the original fills
//! them at run time. The specifiers used by the data (stock, OAE, GWX) are a small printf
//! subset: `%s`, `%c`, `%d` with optional `0` padding and width (`%02d`, `%3d`), `%f` with
//! precision (`%.0f`, `%.02f`, `%03.0f`), and `%%`. [`format()`] implements that subset and
//! never fails: a placeholder without an argument is kept as written, an argument of the
//! wrong kind is converted.

/// One argument for [`format()`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arg<'a> {
    /// Text (`%s`).
    Str(&'a str),
    /// Integer (`%d`).
    Int(i64),
    /// Real number (`%f`).
    Float(f64),
}

impl Arg<'_> {
    fn as_f64(&self) -> f64 {
        match *self {
            Arg::Str(s) => s.trim().parse().unwrap_or(0.0),
            Arg::Int(i) => i as f64,
            Arg::Float(f) => f,
        }
    }

    fn as_i64(&self) -> i64 {
        match *self {
            Arg::Str(s) => s.trim().parse().unwrap_or(0),
            Arg::Int(i) => i,
            Arg::Float(f) => f.round() as i64,
        }
    }
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(s: &'a str) -> Self {
        Arg::Str(s)
    }
}

impl<'a> From<&'a String> for Arg<'a> {
    fn from(s: &'a String) -> Self {
        Arg::Str(s)
    }
}

impl From<i64> for Arg<'_> {
    fn from(v: i64) -> Self {
        Arg::Int(v)
    }
}

impl From<i32> for Arg<'_> {
    fn from(v: i32) -> Self {
        Arg::Int(i64::from(v))
    }
}

impl From<u32> for Arg<'_> {
    fn from(v: u32) -> Self {
        Arg::Int(i64::from(v))
    }
}

impl From<f64> for Arg<'_> {
    fn from(v: f64) -> Self {
        Arg::Float(v)
    }
}

impl From<f32> for Arg<'_> {
    fn from(v: f32) -> Self {
        Arg::Float(f64::from(v))
    }
}

/// The first `;`-separated alternative of a menu string or layout name (`Kts;knots` →
/// `Kts`), untrimmed. [`crate::Ui::menu_string`] gives a string id's, trimmed at the end.
pub fn first_alternative(s: &str) -> &str {
    s.split(';').next().unwrap_or(s)
}

/// Fills a template: `%[flags][width][.precision]conv` with flags `-`, `0`, `+`, blank;
/// conversions `d i u` (integer), `f F` (real, default precision 6), `s`, `c`, `x X`, and
/// `%%`. Arguments are used in order.
pub fn format(template: &str, args: &[Arg<'_>]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = args.iter();
    let mut rest = template;
    while let Some(pos) = rest.find('%') {
        out.push_str(&rest[..pos]);
        let spec = &rest[pos..];
        match parse_spec(spec) {
            Some((len, Spec { conv: '%', .. })) => {
                out.push('%');
                rest = &spec[len..];
            }
            Some((len, s)) => {
                match next.next() {
                    Some(arg) => out.push_str(&s.apply(arg)),
                    None => out.push_str(&spec[..len]),
                }
                rest = &spec[len..];
            }
            None => {
                out.push('%');
                rest = &spec[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The number of placeholders that take an argument.
pub fn placeholder_count(template: &str) -> usize {
    let mut n = 0;
    let mut rest = template;
    while let Some(pos) = rest.find('%') {
        let spec = &rest[pos..];
        match parse_spec(spec) {
            Some((len, s)) => {
                n += usize::from(s.conv != '%');
                rest = &spec[len..];
            }
            None => rest = &spec[1..],
        }
    }
    n
}

#[derive(Debug, Clone, Copy)]
struct Spec {
    left: bool,
    zero: bool,
    plus: bool,
    blank: bool,
    width: usize,
    precision: Option<usize>,
    conv: char,
}

/// Parses a specifier at the start of `s` (which begins with `%`): its byte length and
/// meaning, `None` when it is not one.
fn parse_spec(s: &str) -> Option<(usize, Spec)> {
    let b = s.as_bytes();
    let mut i = 1;
    let mut spec = Spec {
        left: false,
        zero: false,
        plus: false,
        blank: false,
        width: 0,
        precision: None,
        conv: '%',
    };
    while let Some(&c) = b.get(i) {
        match c {
            b'-' => spec.left = true,
            b'0' => spec.zero = true,
            b'+' => spec.plus = true,
            b' ' => spec.blank = true,
            _ => break,
        }
        i += 1;
    }
    while let Some(c) = b.get(i).filter(|c| c.is_ascii_digit()) {
        spec.width = (spec.width * 10 + usize::from(c - b'0')).min(64);
        i += 1;
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        let mut p = 0;
        while let Some(c) = b.get(i).filter(|c| c.is_ascii_digit()) {
            p = (p * 10 + usize::from(c - b'0')).min(17);
            i += 1;
        }
        spec.precision = Some(p);
    }
    // Length modifiers are accepted and ignored.
    while matches!(b.get(i), Some(b'l' | b'h')) {
        i += 1;
    }
    let conv = *b.get(i)?;
    if !b"diufFscxX%".contains(&conv) {
        return None;
    }
    spec.conv = char::from(conv);
    Some((i + 1, spec))
}

impl Spec {
    fn apply(&self, arg: &Arg<'_>) -> String {
        let body = match self.conv {
            'd' | 'i' | 'u' => self.sign(arg.as_i64() < 0, arg.as_i64().unsigned_abs().to_string()),
            'x' => format!("{:x}", arg.as_i64()),
            'X' => format!("{:X}", arg.as_i64()),
            'f' | 'F' => {
                let v = arg.as_f64();
                let p = self.precision.unwrap_or(6);
                self.sign(v.is_sign_negative() && v != 0.0, format!("{:.p$}", v.abs()))
            }
            'c' => match arg {
                Arg::Str(s) => s.chars().next().map(String::from).unwrap_or_default(),
                other => char::from_u32(other.as_i64() as u32)
                    .map(String::from)
                    .unwrap_or_default(),
            },
            _ => {
                let s = match arg {
                    Arg::Str(s) => (*s).to_string(),
                    Arg::Int(i) => i.to_string(),
                    Arg::Float(f) => f.to_string(),
                };
                match self.precision {
                    Some(p) => s.chars().take(p).collect(),
                    None => s,
                }
            }
        };
        let len = body.chars().count();
        if len >= self.width {
            return body;
        }
        let pad = self.width - len;
        if self.left {
            format!("{body}{}", " ".repeat(pad))
        } else if self.zero && matches!(self.conv, 'd' | 'i' | 'u' | 'f' | 'F') {
            // Zero padding goes after the sign.
            let (sign, digits) = match body.chars().next() {
                Some(c @ ('-' | '+' | ' ')) => (c.to_string(), &body[1..]),
                _ => (String::new(), body.as_str()),
            };
            format!("{sign}{}{digits}", "0".repeat(pad))
        } else {
            format!("{}{body}", " ".repeat(pad))
        }
    }

    fn sign(&self, negative: bool, digits: String) -> String {
        if negative {
            format!("-{digits}")
        } else if self.plus {
            format!("+{digits}")
        } else if self.blank {
            format!(" {digits}")
        } else {
            digits
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_specifiers() {
        assert_eq!(format("Realism %d%%", &[29.into()]), "Realism 29%");
        assert_eq!(format("%02d:%02d", &[7.into(), 5.into()]), "07:05");
        assert_eq!(format("%03.0f", &[45.4.into()]), "045");
        assert_eq!(format("%.02f", &[500.0.into()]), "500.00");
        assert_eq!(format("%.1f kn", &[(-3.25).into()]), "-3.2 kn");
        assert_eq!(format("%3d|", &[5.into()]), "  5|");
        assert_eq!(format("%-3d|", &[5.into()]), "5  |");
        assert_eq!(format("%04d", &[(-12).into()]), "-012");
        assert_eq!(format("%s||%s", &["a".into(), "b".into()]), "a||b");
        assert_eq!(format("%c", &[Arg::Int(65)]), "A");
    }

    #[test]
    fn lenient() {
        assert_eq!(
            format("%d and %s", &[1.into()]),
            "1 and %s",
            "missing argument"
        );
        assert_eq!(format("50%", &[]), "50%", "lone percent");
        assert_eq!(format("%, s", &["x".into()]), "%, s", "not a specifier");
        assert_eq!(format("%d", &["17".into()]), "17", "converted");
        assert_eq!(placeholder_count("%s %d%% %.0f"), 3);
    }
}
