//! Event kinds without a mapping of their own, read from their one-line debug text into
//! JSON records (part of [`super`]).

use serde_json::{Map, Value};

/// `CamelCase` as `snake_case`.
pub fn snake_case(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(char::is_ascii_lowercase);
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower)
            {
                out.push('_');
            }
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// An event kind's debug text as a record: the variant's name in snake case and its
/// fields as JSON (`UnitId(n)` as the unit's name through `names`, `Some(v)` as `v`,
/// `None` as null, ids as numbers, vectors as arrays (a mission-frame `DVec3` in the
/// trace's frame, `[east, north, up]`), unit variants as snake-case
/// strings, other wrappers as `{name: value}`). Text it cannot read comes back whole as a
/// `debug` field.
pub fn debug_record(text: &str, names: &dyn Fn(u32) -> Value) -> (String, Map<String, Value>) {
    let mut p = DebugText {
        s: text.as_bytes(),
        i: 0,
        names,
    };
    let Some(variant) = p.ident() else {
        return ("unknown".into(), debug_only(text));
    };
    let kind = snake_case(variant);
    let fields = match p.peek() {
        None => Some(Map::new()),
        Some(b'{') => p.fields(0),
        Some(b'(') => p.values(0).map(|v| {
            let mut m = Map::new();
            m.insert("value".into(), collapse(v));
            m
        }),
        Some(_) => None,
    };
    (kind, fields.unwrap_or_else(|| debug_only(text)))
}

fn debug_only(text: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("debug".into(), text.into());
    m
}

/// A one-element list as its element, else an array.
fn collapse(mut v: Vec<Value>) -> Value {
    if v.len() == 1 {
        v.pop().unwrap_or(Value::Null)
    } else {
        Value::Array(v)
    }
}

/// A reader of Rust's one-line debug text (`Name { a: 1, b: Some(UnitId(2)) }`).
struct DebugText<'a> {
    s: &'a [u8],
    i: usize,
    names: &'a dyn Fn(u32) -> Value,
}

/// Deepest nesting read; anything deeper is given up on.
const MAX_DEPTH: usize = 24;

impl<'a> DebugText<'a> {
    fn peek(&mut self) -> Option<u8> {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        let hit = self.peek() == Some(c);
        if hit {
            self.i += 1;
        }
        hit
    }

    fn ident(&mut self) -> Option<&'a str> {
        self.peek();
        let start = self.i;
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
        {
            self.i += 1;
        }
        (self.i > start)
            .then(|| std::str::from_utf8(&self.s[start..self.i]).ok())
            .flatten()
    }

    /// `{ a: v, b: v, .. }` after a struct's name.
    fn fields(&mut self, depth: usize) -> Option<Map<String, Value>> {
        if !self.eat(b'{') {
            return None;
        }
        let mut m = Map::new();
        loop {
            if self.eat(b'}') {
                return Some(m);
            }
            if self.s[self.i..].starts_with(b"..") {
                self.i += 2;
                continue;
            }
            let key = self.ident()?;
            if !self.eat(b':') {
                return None;
            }
            let v = self.value(depth + 1)?;
            m.insert(key.to_string(), v);
            if !self.eat(b',') && self.peek() != Some(b'}') {
                return None;
            }
        }
    }

    /// `(v, v)` or `[v, v]`: the values.
    fn values(&mut self, depth: usize) -> Option<Vec<Value>> {
        let close = match self.peek()? {
            b'(' => b')',
            b'[' => b']',
            _ => return None,
        };
        self.i += 1;
        let mut out = Vec::new();
        loop {
            if self.eat(close) {
                return Some(out);
            }
            out.push(self.value(depth + 1)?);
            if !self.eat(b',') && self.peek() != Some(close) {
                return None;
            }
        }
    }

    /// `{k: v}` (a map) or `{v, v}` (a set).
    fn map(&mut self, depth: usize) -> Option<Value> {
        self.i += 1;
        let (mut m, mut set) = (Map::new(), Vec::new());
        loop {
            if self.eat(b'}') {
                return Some(if set.is_empty() {
                    Value::Object(m)
                } else {
                    Value::Array(set)
                });
            }
            let k = self.value(depth + 1)?;
            if self.eat(b':') {
                let key = match k {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                m.insert(key, self.value(depth + 1)?);
            } else {
                set.push(k);
            }
            if !self.eat(b',') && self.peek() != Some(b'}') {
                return None;
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        match self.peek()? {
            b'"' => self.string().map(Value::String),
            b'\'' => self.char_lit().map(|c| Value::String(c.to_string())),
            b'[' => self.values(depth).map(Value::Array),
            b'(' => self.values(depth).map(collapse),
            b'{' => self.map(depth),
            b'-' | b'0'..=b'9' => self.number(),
            _ => self.named(depth),
        }
    }

    /// A value that starts with a name: a struct, a tuple struct or variant, a unit
    /// variant, `true`/`false`, `None`, `inf`/`NaN`.
    fn named(&mut self, depth: usize) -> Option<Value> {
        let name = self.ident()?;
        match self.peek() {
            Some(b'{') => self.fields(depth).map(Value::Object),
            Some(b'(') => {
                let mut v = self.values(depth)?;
                Some(match name {
                    "UnitId" if v.len() == 1 => match v[0].as_u64() {
                        Some(n) => (self.names)(u32::try_from(n).unwrap_or(u32::MAX)),
                        None => collapse(v),
                    },
                    "Some" => collapse(v),
                    "DVec3" => {
                        match [v.first(), v.get(1), v.get(2)].map(|n| n.and_then(Value::as_f64)) {
                            [Some(x), Some(y), Some(z)] if v.len() == 3 => {
                                let [x, y, z] = super::trace_frame(glam::DVec3::new(x, y, z));
                                serde_json::json!([x, y, z])
                            }
                            _ => Value::Array(v),
                        }
                    }
                    "DVec2" | "Vec2" | "Vec3" => Value::Array(v),
                    _ if name.ends_with("Id") || name == "Tick" => collapse(v),
                    _ => {
                        let mut m = Map::new();
                        let inner = if v.len() == 1 {
                            v.pop().unwrap_or(Value::Null)
                        } else {
                            Value::Array(v)
                        };
                        m.insert(snake_case(name), inner);
                        Value::Object(m)
                    }
                })
            }
            _ => Some(match name {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                "None" | "inf" | "NaN" => Value::Null,
                _ => Value::String(snake_case(name)),
            }),
        }
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.i;
        while self
            .s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'+' | b'_'))
        {
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).ok()?;
        if let Ok(n) = text.parse::<i64>() {
            return Some(n.into());
        }
        if let Ok(n) = text.parse::<u64>() {
            return Some(n.into());
        }
        let f: f64 = text.parse().ok()?;
        Some(serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number))
    }

    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut out = String::new();
        let rest = std::str::from_utf8(&self.s[self.i..]).ok()?;
        let mut chars = rest.char_indices();
        while let Some((k, c)) = chars.next() {
            match c {
                '"' => {
                    self.i += k + 1;
                    return Some(out);
                }
                '\\' => out.push(unescape(&mut chars)?),
                c => out.push(c),
            }
        }
        None
    }

    fn char_lit(&mut self) -> Option<char> {
        self.i += 1;
        let rest = std::str::from_utf8(&self.s[self.i..]).ok()?;
        let mut chars = rest.char_indices();
        let c = match chars.next()?.1 {
            '\\' => unescape(&mut chars)?,
            c => c,
        };
        let (k, end) = chars.next()?;
        (end == '\'').then(|| {
            self.i += k + 1;
            c
        })
    }
}

/// The character after a `\` of debug text.
fn unescape(chars: &mut std::str::CharIndices) -> Option<char> {
    Some(match chars.next()?.1 {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        '0' => '\0',
        'u' => {
            if chars.next()?.1 != '{' {
                return None;
            }
            let mut code = String::new();
            for (_, c) in chars.by_ref() {
                if c == '}' {
                    break;
                }
                code.push(c);
            }
            char::from_u32(u32::from_str_radix(&code, 16).ok()?)?
        }
        c => c,
    })
}
