//! Just enough JSON to read a compiler's mind.
//!
//! Written rather than taken from a crate for one reason: this is the only path
//! in the project that turns a third party's output into an identity, and an
//! identity is the thing a wrong answer is served from. A parser small enough
//! to read in one sitting and tested against the cases that actually occur is
//! worth more here than a parser nobody in this repository has read.
//!
//! Two deliberate narrownesses:
//!
//! - **Objects keep their order.** Not a map. The canonical form of an AST
//!   subtree is derived from this, and a map would make the identity depend on
//!   a hash seed.
//! - **Numbers stay as text.** Nothing here does arithmetic, and parsing
//!   `1e308` into a float and printing it back is a way to make two different
//!   inputs hash the same.
//!
//! - **A trailing comma before a close is accepted.** Not a liberty taken for
//!   tidiness: a `tsconfig.json` is not JSON. TypeScript's own parser accepts
//!   comments and trailing commas, and OpenHarmony's SDK ships a tsconfig that
//!   uses one - `},` then `]` at byte 26796 of
//!   `ets/build-tools/ets-loader/tsconfig.json` in 26.0.0.38-Beta, where the
//!   5.1.0.107 release on the other host has none. Refusing it meant the ArkTS
//!   route worked on one machine and not the other over a comma, and a reader
//!   of a toolchain's own configuration has to read what the toolchain ships.
//!   Exactly ONE comma is allowed, and only immediately before the close:
//!   `[1,,2]` and `[,]` are still refused, because accepting those would be
//!   accepting a document nobody meant to write.
//!
//! Depth is capped. A compiler AST nests as deeply as the expressions in the
//! program, and an unbounded recursive descent over an untrusted 12 MB document
//! is a stack overflow waiting for the right input — which would be a crash
//! rather than a refusal, and this project refuses.

const MAX_DEPTH: usize = 512;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// Held as written, never as a float.
    Number(String),
    String(String),
    Array(Vec<Value>),
    /// Ordered, because the order is part of what we hash.
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// A string field, by key. The shape almost every caller here wants.
    pub fn str_at(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| v.as_str())
    }
}

/// Write a value back out, for the one case that needs it: a compiler whose
/// settings have no command-line flag and must arrive in a config file.
///
/// Compact and in the order the object holds, which is the order it was read
/// in. That is not a style choice — the same two narrownesses the parser
/// documents apply backwards. A map would reorder the keys and a float would
/// reprint `1e308` as something else, and a config file this writes is hashed
/// into a key.
///
/// It does not pretty-print. Nothing reads these but a compiler, and an
/// indented form is a second thing to keep in step with the digest.
pub fn render(v: &Value) -> String {
    let mut s = String::new();
    write(v, &mut s);
    s
}

fn write(v: &Value, s: &mut String) {
    match v {
        Value::Null => s.push_str("null"),
        Value::Bool(true) => s.push_str("true"),
        Value::Bool(false) => s.push_str("false"),
        // As written. The parser kept the text for a reason and printing it
        // back through a float would undo it.
        Value::Number(n) => s.push_str(n),
        Value::String(t) => quote(t, s),
        Value::Array(items) => {
            s.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                write(item, s);
            }
            s.push(']');
        }
        Value::Object(fields) => {
            s.push('{');
            for (i, (k, value)) in fields.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                quote(k, s);
                s.push(':');
                write(value, s);
            }
            s.push('}');
        }
    }
}

/// A JSON string. Everything below 0x20 is escaped, because a raw control
/// character in a config file is a parse error at the other end rather than
/// something a compiler forgives.
fn quote(t: &str, s: &mut String) {
    s.push('"');
    for c in t.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                s.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => s.push(c),
        }
    }
    s.push('"');
}

pub fn parse(text: &str) -> Result<Value, String> {
    let bytes = text.as_bytes();
    let mut p = Parser { bytes, at: 0 };
    p.space();
    let v = p.value(0)?;
    p.space();
    if p.at != bytes.len() {
        return Err(format!("trailing input at byte {}", p.at));
    }
    Ok(v)
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Parser<'a> {
    fn space(&mut self) {
        while let Some(c) = self.bytes.get(self.at) {
            if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!(
                "expected {:?} at byte {}, found {:?}",
                c as char,
                self.at,
                self.peek().map(|b| b as char)
            ))
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(())
        } else {
            Err(format!("expected {word} at byte {}", self.at))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err(format!("nested deeper than {MAX_DEPTH} at byte {}", self.at));
        }
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => Ok(Value::String(self.string()?)),
            Some(b't') => {
                self.literal("true")?;
                Ok(Value::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Value::Bool(false))
            }
            Some(b'n') => {
                self.literal("null")?;
                Ok(Value::Null)
            }
            Some(c) if c == b'-' || c.is_ascii_digit() => self.number(),
            other => Err(format!(
                "unexpected {:?} at byte {}",
                other.map(|b| b as char),
                self.at
            )),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, String> {
        self.expect(b'{')?;
        let mut fields = Vec::new();
        self.space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(fields));
        }
        loop {
            self.space();
            let key = self.string()?;
            self.space();
            self.expect(b':')?;
            self.space();
            let value = self.value(depth + 1)?;
            fields.push((key, value));
            self.space();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    // A TRAILING COMMA, WHICH A REAL tsconfig REALLY HAS. See
                    // the header: one comma, and only here.
                    self.space();
                    if self.peek() == Some(b'}') {
                        self.at += 1;
                        return Ok(Value::Object(fields));
                    }
                }
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Object(fields));
                }
                other => {
                    return Err(format!(
                        "expected , or }} at byte {}, found {:?}",
                        self.at,
                        other.map(|b| b as char)
                    ))
                }
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.space();
            items.push(self.value(depth + 1)?);
            self.space();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.space();
                    if self.peek() == Some(b']') {
                        self.at += 1;
                        return Ok(Value::Array(items));
                    }
                }
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                other => {
                    return Err(format!(
                        "expected , or ] at byte {}, found {:?}",
                        self.at,
                        other.map(|b| b as char)
                    ))
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let c = self
                .peek()
                .ok_or_else(|| format!("unterminated string at byte {}", self.at))?;
            self.at += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let e = self
                        .peek()
                        .ok_or_else(|| format!("unterminated escape at byte {}", self.at))?;
                    self.at += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.unicode()?),
                        other => {
                            return Err(format!(
                                "unknown escape \\{} at byte {}",
                                other as char, self.at
                            ))
                        }
                    }
                }
                // Multi-byte UTF-8 passes through a byte at a time; the input
                // came from str, so the sequence is already valid.
                _ => {
                    let start = self.at - 1;
                    let len = utf8_len(c);
                    self.at = start + len;
                    let slice = self
                        .bytes
                        .get(start..self.at)
                        .ok_or_else(|| format!("truncated UTF-8 at byte {start}"))?;
                    out.push_str(std::str::from_utf8(slice).map_err(|e| e.to_string())?);
                }
            }
        }
    }

    fn unicode(&mut self) -> Result<char, String> {
        let hex = self
            .bytes
            .get(self.at..self.at + 4)
            .ok_or_else(|| format!("truncated \\u escape at byte {}", self.at))?;
        let hex = std::str::from_utf8(hex).map_err(|e| e.to_string())?;
        let n = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        self.at += 4;

        // A surrogate half on its own is not a character. Clang does not emit
        // these, so rather than guess, say so.
        if (0xD800..=0xDBFF).contains(&n) {
            let tail = self.bytes.get(self.at..self.at + 2);
            if tail != Some(b"\\u") {
                return Err(format!("lone high surrogate at byte {}", self.at));
            }
            self.at += 2;
            let low = self
                .bytes
                .get(self.at..self.at + 4)
                .ok_or_else(|| format!("truncated surrogate pair at byte {}", self.at))?;
            let low = u32::from_str_radix(
                std::str::from_utf8(low).map_err(|e| e.to_string())?,
                16,
            )
            .map_err(|e| e.to_string())?;
            self.at += 4;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(format!("bad surrogate pair at byte {}", self.at));
            }
            let combined = 0x10000 + ((n - 0xD800) << 10) + (low - 0xDC00);
            return char::from_u32(combined)
                .ok_or_else(|| format!("bad scalar value at byte {}", self.at));
        }
        char::from_u32(n).ok_or_else(|| format!("bad scalar value at byte {}", self.at))
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.at += 1;
            } else {
                break;
            }
        }
        if start == self.at {
            return Err(format!("empty number at byte {start}"));
        }
        Ok(Value::Number(
            std::str::from_utf8(&self.bytes[start..self.at])
                .map_err(|e| e.to_string())?
                .to_string(),
        ))
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_trailing_comma_is_accepted_before_a_close_and_nowhere_else() {
        // WHY THIS IS HERE AND NOT A TIDINESS. OpenHarmony ships an
        // `ets-loader/tsconfig.json` with `},` immediately before a `]`,
        // and TypeScript reads it without complaint because a tsconfig is
        // JSONC. Refusing it made the ArkTS route work on one host and
        // not the other over one byte.
        let a = parse("[1,2,]").expect("a trailing comma in an array");
        assert_eq!(a.as_array().map(|x| x.len()), Some(2));
        let o = parse("{\"a\":1,\"b\":2,}").expect("a trailing comma in an object");
        assert_eq!(o.str_at("b"), None);
        assert!(o.get("b").is_some(), "the last field survived the comma");

        // AND NOT A LICENCE FOR ANYTHING ELSE. These are documents nobody
        // meant to write, and accepting them would be accepting a typo as
        // data - which in this file becomes an identity.
        assert!(parse("[1,,2]").is_err(), "a hole in an array");
        assert!(parse("[,]").is_err(), "a comma and nothing else");
        assert!(parse("{,}").is_err(), "the same in an object");
        assert!(parse("[1,2,,]").is_err(), "two trailing commas");
    }
    use super::*;

    #[test]
    fn rendering_a_parsed_document_round_trips() {
        // Key order, number text and escapes all survive, because a config
        // file this writes is hashed into a key.
        for text in [
            "null",
            "true",
            "[1,2,3]",
            "{\"b\":1,\"a\":2}",
            "{\"n\":1e308,\"s\":\"a\\\"b\\\\c\\nd\",\"deep\":{\"x\":[{}]}}",
        ] {
            let once = parse(text).unwrap();
            let printed = render(&once);
            assert_eq!(
                parse(&printed).unwrap(),
                once,
                "{text} printed as {printed}"
            );
        }
        assert_eq!(render(&parse("{\"b\":1,\"a\":2}").unwrap()), "{\"b\":1,\"a\":2}");
    }

    #[test]
    fn a_control_character_is_escaped_rather_than_written_raw() {
        let v = Value::String("a\u{1}b".into());
        assert_eq!(render(&v), "\"a\\u0001b\"");
        assert_eq!(parse(&render(&v)).unwrap(), v);
    }

    #[test]
    fn scalars() {
        assert_eq!(parse("null").unwrap(), Value::Null);
        assert_eq!(parse("true").unwrap(), Value::Bool(true));
        assert_eq!(parse("false").unwrap(), Value::Bool(false));
        assert_eq!(parse(" 42 ").unwrap(), Value::Number("42".into()));
        assert_eq!(parse("-1.5e3").unwrap(), Value::Number("-1.5e3".into()));
        assert_eq!(parse(r#""hi""#).unwrap(), Value::String("hi".into()));
    }

    #[test]
    fn a_number_keeps_its_spelling() {
        // Two numbers that a float round-trip could flatten into one.
        let a = parse("1.0").unwrap();
        let b = parse("1").unwrap();
        assert_ne!(a, b, "1.0 and 1 must not hash the same");
    }

    #[test]
    fn object_order_is_kept() {
        let v = parse(r#"{"b": 1, "a": 2}"#).unwrap();
        match v {
            Value::Object(fields) => {
                assert_eq!(fields[0].0, "b");
                assert_eq!(fields[1].0, "a");
            }
            other => panic!("not an object: {other:?}"),
        }
    }

    #[test]
    fn nesting_and_lookup() {
        let v = parse(r#"{"inner": [{"kind": "FunctionDecl", "name": "f"}]}"#).unwrap();
        let first = &v.get("inner").unwrap().as_array().unwrap()[0];
        assert_eq!(first.str_at("kind"), Some("FunctionDecl"));
        assert_eq!(first.str_at("name"), Some("f"));
    }

    #[test]
    fn empty_containers() {
        assert_eq!(parse("{}").unwrap(), Value::Object(vec![]));
        assert_eq!(parse("[]").unwrap(), Value::Array(vec![]));
        assert_eq!(parse(r#"{"a": {}, "b": []}"#).unwrap().get("a"), Some(&Value::Object(vec![])));
    }

    #[test]
    fn escapes() {
        let v = parse(r#""a\"b\\c\/d\ne\tf""#).unwrap();
        assert_eq!(v.as_str(), Some("a\"b\\c/d\ne\tf"));
    }

    #[test]
    fn a_windows_path_in_a_string_survives() {
        // Every loc.file in a clang dump on this host looks like this.
        let v = parse(r#"{"file": "C:\\Program Files (x86)\\Windows Kits\\10\\x.h"}"#).unwrap();
        assert_eq!(
            v.str_at("file"),
            Some(r"C:\Program Files (x86)\Windows Kits\10\x.h")
        );
    }

    #[test]
    fn unicode_escapes() {
        assert_eq!(parse(r#""\u0041""#).unwrap().as_str(), Some("A"));
        // A surrogate pair, spelled the way JSON requires.
        assert_eq!(parse(r#""\ud83d\ude00""#).unwrap().as_str(), Some("\u{1f600}"));
    }

    #[test]
    fn a_lone_surrogate_is_refused_rather_than_guessed() {
        assert!(parse(r#""\ud83d""#).is_err());
    }

    #[test]
    fn multibyte_utf8_passes_through() {
        assert_eq!(parse("\"caf\u{e9}\"").unwrap().as_str(), Some("caf\u{e9}"));
    }

    #[test]
    fn malformed_input_is_an_error_not_a_panic() {
        for bad in [
            "",
            "{",
            "}",
            "[1,",
            r#"{"a"}"#,
            r#"{"a": }"#,
            "tru",
            r#""unterminated"#,
            "{} {}",
            "[1] 2",
            // `{"a": 1,}` USED TO BE ON THIS LIST and is now accepted,
            // deliberately: see the header and
            // `a_trailing_comma_is_accepted_before_a_close_and_nowhere_else`.
            // A tsconfig is JSONC and OpenHarmony ships one with a trailing
            // comma, so refusing it made a route work on one host only.
            // `"[1,"` below still fails: a comma at the end of the input is
            // not a comma before a close.
        ] {
            assert!(parse(bad).is_err(), "should have failed: {bad:?}");
        }
    }

    #[test]
    fn depth_is_capped_rather_than_overflowing_the_stack() {
        let deep = "[".repeat(MAX_DEPTH + 10) + &"]".repeat(MAX_DEPTH + 10);
        let err = parse(&deep).unwrap_err();
        assert!(err.contains("nested deeper"), "{err}");
    }

    #[test]
    fn a_realistic_fragment() {
        // Trimmed from an actual clang -ast-dump=json run.
        let text = r#"{
          "id": "0x21da1c0b488",
          "kind": "TranslationUnitDecl",
          "loc": {},
          "inner": [
            {
              "id": "0x21da1c0c368",
              "kind": "RecordDecl",
              "loc": { "offset": 212, "file": "include\\shape.h", "line": 13, "col": 8 },
              "name": "rect",
              "tagUsed": "struct",
              "completeDefinition": true,
              "inner": [
                { "id": "0x1", "kind": "FieldDecl", "name": "w",
                  "type": { "qualType": "int" } },
                { "id": "0x2", "kind": "FieldDecl", "name": "h",
                  "type": { "qualType": "int" } }
              ]
            }
          ]
        }"#;
        let v = parse(text).unwrap();
        let decls = v.get("inner").unwrap().as_array().unwrap();
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].str_at("name"), Some("rect"));
        assert_eq!(
            decls[0].get("loc").unwrap().str_at("file"),
            Some(r"include\shape.h")
        );
        let fields = decls[0].get("inner").unwrap().as_array().unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[1].str_at("name"), Some("h"));
    }
}
