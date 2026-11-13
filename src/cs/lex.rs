//! C# tokens.
//!
//! The shape follows [`crate::cc::lex`] — a flat vector of tokens with their
//! source position, no lookahead buffer, no interning — because the parser
//! above it is a recursive descent that wants a slice it can index.
//!
//! Three things make C# lexing unlike C's, and all three are handled here
//! rather than left for the parser to untangle:
//!
//! - **Interpolated strings.** `$"a{b + 1}c"` holds EXPRESSIONS. The lexer
//!   cannot know where they end without balancing braces, so it emits the
//!   whole literal as one token carrying its parts, and the parser re-enters
//!   the lexer on each hole.
//! - **`<` is ambiguous.** `a < b` and `List<int>` use the same character,
//!   and nothing local disambiguates them. The lexer never decides: it emits
//!   `Lt` and the parser speculates.
//! - **Contextual keywords.** `var`, `value`, `yield`, `async`, `await`,
//!   `from`, `where`, `select` are identifiers in most positions and keywords
//!   in a few. They are lexed as identifiers; the parser asks.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    /// An identifier, or a contextual keyword the parser may reinterpret.
    Ident(String),
    /// A reserved word. Held as text so the parser matches on `&str` rather
    /// than on a hundred-variant enum.
    Keyword(String),
    Int(String),
    Real(String),
    Char(char),
    Str(String),
    /// `$"..."`: the literal parts and the source text of each hole, in
    /// order. `parts.len() == holes.len() + 1` always.
    Interp { parts: Vec<String>, holes: Vec<String> },
    Punct(String),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub line: u32,
    pub col: u32,
}

impl Token {
    pub fn is_punct(&self, s: &str) -> bool {
        matches!(&self.tok, Tok::Punct(p) if p == s)
    }
    pub fn is_keyword(&self, s: &str) -> bool {
        matches!(&self.tok, Tok::Keyword(k) if k == s)
    }
    /// A contextual keyword: lexed as an identifier, read as a keyword here.
    pub fn is_ident(&self, s: &str) -> bool {
        matches!(&self.tok, Tok::Ident(i) if i == s)
    }
    pub fn ident(&self) -> Option<&str> {
        match &self.tok {
            Tok::Ident(i) => Some(i),
            // A keyword is a legal identifier after `@`, and `value` et al are
            // identifiers anywhere the parser is not asking for them.
            _ => None,
        }
    }
    pub fn at(&self) -> String {
        format!("{}:{}", self.line, self.col)
    }
}

/// Every reserved word in C# 12. `var` is NOT here: it is contextual.
const KEYWORDS: &[&str] = &[
    "abstract", "as", "base", "bool", "break", "byte", "case", "catch", "char",
    "checked", "class", "const", "continue", "decimal", "default", "delegate",
    "do", "double", "else", "enum", "event", "explicit", "extern", "false",
    "finally", "fixed", "float", "for", "foreach", "goto", "if", "implicit",
    "in", "int", "interface", "internal", "is", "lock", "long", "namespace",
    "new", "null", "object", "operator", "out", "override", "params",
    "private", "protected", "public", "readonly", "ref", "return", "sbyte",
    "sealed", "short", "sizeof", "stackalloc", "static", "string", "struct",
    "switch", "this", "throw", "true", "try", "typeof", "uint", "ulong",
    "unchecked", "unsafe", "ushort", "using", "virtual", "void", "volatile",
    "while",
];

/// Punctuators, longest first. The order IS the algorithm: `>>=` has to be
/// tried before `>>`, and `>>` before `>`.
///
/// `>>` is deliberately absent from the two-character list and split by the
/// parser instead, because `List<List<int>>` ends with two closing angles and
/// a lexer that produced a shift operator there would need the parser to
/// un-merge it.
const PUNCT: &[&str] = &[
    "<<=", ">>=", "...", "??=",
    "=>", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=",
    "/=", "%=", "&=", "|=", "^=", "->", "::", "??", "?.", "<<",
    "{", "}", "(", ")", "[", "]", ";", ",", ".", ":", "?", "=", "+", "-", "*",
    "/", "%", "&", "|", "^", "!", "~", "<", ">", "@", "#", "$",
];

pub struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
    line: u32,
    col: u32,
    /// The symbols `#if` tests, from the caller's build.
    defines: Vec<String>,
    /// One frame per open `#if`: whether this branch is kept, and whether any
    /// branch of the group has been taken.
    conditions: Vec<(bool, bool)>,
}

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    lex_with(src, &[])
}

/// Lex with the build's conditional symbols.
///
/// The preprocessor is EVALUATED rather than skipped. Skipping kept both
/// branches of every `#if`, which is a parse error on any file whose branches
/// declare different members - and that is most files that have an `#if`.
pub fn lex_with(src: &str, defines: &[String]) -> Result<Vec<Token>, String> {
    Lexer {
        b: src.as_bytes(),
        i: 0,
        line: 1,
        col: 1,
        defines: defines.to_vec(),
        conditions: Vec::new(),
    }
    .run()
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> u8 {
        *self.b.get(self.i).unwrap_or(&0)
    }
    fn peek_at(&self, n: usize) -> u8 {
        *self.b.get(self.i + n).unwrap_or(&0)
    }
    fn bump(&mut self) -> u8 {
        let c = self.peek();
        self.i += 1;
        if c == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        c
    }
    fn starts(&self, s: &str) -> bool {
        self.b[self.i..].starts_with(s.as_bytes())
    }

    fn run(mut self) -> Result<Vec<Token>, String> {
        let mut out = Vec::new();
        loop {
            self.trivia()?;
            if self.i >= self.b.len() {
                if !self.conditions.is_empty() {
                    return Err(format!(
                        "{}: {} #if without #endif",
                        self.line,
                        self.conditions.len()
                    ));
                }
                out.push(self.tok(Tok::Eof));
                return Ok(out);
            }
            let line = self.line;
            let col = self.col;
            let t = self.one()?;
            out.push(Token { tok: t, line, col });
        }
    }

    fn tok(&self, t: Tok) -> Token {
        Token {
            tok: t,
            line: self.line,
            col: self.col,
        }
    }

    /// Whitespace, both comment forms, and preprocessor lines.
    ///
    /// The preprocessor is EVALUATED. The defines come from the caller, which
    /// is the only place they exist: they are a property of the build, not of
    /// the file. A branch that is not kept is skipped a character at a time
    /// rather than by searching for the matching `#endif`, because the skipped
    /// region may itself contain conditionals.
    fn trivia(&mut self) -> Result<(), String> {
        loop {
            match self.peek() {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    self.bump();
                }
                b'/' if self.peek_at(1) == b'/' => {
                    while self.i < self.b.len() && self.peek() != b'\n' {
                        self.bump();
                    }
                }
                b'/' if self.peek_at(1) == b'*' => {
                    let (l, c) = (self.line, self.col);
                    self.bump();
                    self.bump();
                    loop {
                        if self.i >= self.b.len() {
                            return Err(format!("{l}:{c}: unterminated /* comment"));
                        }
                        if self.peek() == b'*' && self.peek_at(1) == b'/' {
                            self.bump();
                            self.bump();
                            break;
                        }
                        self.bump();
                    }
                }
                b'#' if self.at_line_start() => {
                    self.directive()?;
                }
                // A line inside a `#if` whose condition is false. Skipped a
                // character at a time rather than by searching for `#endif`,
                // because the skipped region may contain nested conditionals.
                _ if self.skipping() && self.i < self.b.len() => {
                    self.bump();
                }
                _ => return Ok(()),
            }
        }
    }

    fn one(&mut self) -> Result<Tok, String> {
        let c = self.peek();
        // `@"raw\path"` and `@class` — the one prefix that changes both string
        // and identifier lexing.
        if c == b'@' {
            if self.peek_at(1) == b'"' {
                self.bump();
                return self.verbatim_string();
            }
            if is_ident_start(self.peek_at(1)) {
                self.bump();
                let name = self.ident_text();
                // `@int` is the identifier `int`, keyword or not.
                return Ok(Tok::Ident(name));
            }
        }
        if c == b'$' && (self.peek_at(1) == b'"' || (self.peek_at(1) == b'@' && self.peek_at(2) == b'"')) {
            self.bump();
            let verbatim = self.peek() == b'@';
            if verbatim {
                self.bump();
            }
            return self.interpolated(verbatim);
        }
        if is_ident_start(c) {
            let name = self.ident_text();
            if KEYWORDS.contains(&name.as_str()) {
                return Ok(Tok::Keyword(name));
            }
            return Ok(Tok::Ident(name));
        }
        if c.is_ascii_digit() || (c == b'.' && self.peek_at(1).is_ascii_digit()) {
            return Ok(self.number());
        }
        if c == b'"' {
            return self.string();
        }
        if c == b'\'' {
            return self.character();
        }
        for p in PUNCT {
            if self.starts(p) {
                for _ in 0..p.len() {
                    self.bump();
                }
                return Ok(Tok::Punct((*p).to_string()));
            }
        }
        Err(format!(
            "{}:{}: what is {:?}",
            self.line,
            self.col,
            c as char
        ))
    }

    /// Whether only whitespace precedes this position on its line. A
    /// directive may be indented - `    #if DEBUG` is ordinary C# - so column
    /// 1 is the wrong test.
    fn at_line_start(&self) -> bool {
        self.b[..self.i]
            .iter()
            .rev()
            .take_while(|c| **c != b'\n')
            .all(|c| *c == b' ' || *c == b'\t' || *c == b'\r')
    }

    /// Whether the current position is inside a branch that is not kept.
    fn skipping(&self) -> bool {
        self.conditions.iter().any(|(keep, _)| !*keep)
    }

    /// One `#` line. `#if`, `#elif`, `#else` and `#endif` are evaluated;
    /// `#define` and `#undef` change the symbol set; `#region`, `#pragma`,
    /// `#line` and `#nullable` are ignored; `#error` is reported, because a
    /// file that says it is wrong is wrong.
    fn directive(&mut self) -> Result<(), String> {
        let (l, c) = (self.line, self.col);
        self.bump(); // the hash
        let start = self.i;
        while self.i < self.b.len() && self.peek() != b'\n' {
            self.bump();
        }
        let text = String::from_utf8_lossy(&self.b[start..self.i]).into_owned();
        let text = text.trim();
        let (word, rest) = match text.find(|ch: char| ch.is_whitespace()) {
            Some(n) => (&text[..n], text[n..].trim()),
            None => (text, ""),
        };
        match word {
            "if" => {
                let keep = !self.skipping() && self.condition(rest)?;
                self.conditions.push((keep, keep));
            }
            "elif" => {
                let Some((_, taken)) = self.conditions.pop() else {
                    return Err(format!("{l}:{c}: #elif without #if"));
                };
                let outer_ok = !self.skipping();
                let keep = outer_ok && !taken && self.condition(rest)?;
                self.conditions.push((keep, taken || keep));
            }
            "else" => {
                let Some((_, taken)) = self.conditions.pop() else {
                    return Err(format!("{l}:{c}: #else without #if"));
                };
                let outer_ok = !self.skipping();
                let keep = outer_ok && !taken;
                self.conditions.push((keep, true));
            }
            "endif" => {
                if self.conditions.pop().is_none() {
                    return Err(format!("{l}:{c}: #endif without #if"));
                }
            }
            "define" => {
                if !self.skipping() && !rest.is_empty() {
                    self.defines.push(rest.to_string());
                }
            }
            "undef" => {
                if !self.skipping() {
                    self.defines.retain(|d| d != rest);
                }
            }
            "error" => {
                if !self.skipping() {
                    return Err(format!("{l}:{c}: #error {rest}"));
                }
            }
            "region" | "endregion" | "pragma" | "line" | "nullable" | "warning" => {}
            other => {
                // An unknown directive is refused rather than skipped: a `#`
                // line nobody understands may be changing what compiles.
                if !self.skipping() {
                    return Err(format!(
                        "{l}:{c}: #{other} is not a directive this lexer knows"
                    ));
                }
            }
        }
        Ok(())
    }

    /// A `#if` expression: symbols, `!`, `&&`, `||`, parentheses, `true` and
    /// `false`, which is the whole grammar the standard allows here.
    fn condition(&self, text: &str) -> Result<bool, String> {
        let toks = cond_tokens(text);
        let mut at = 0usize;
        let v = self.cond_or(&toks, &mut at)?;
        if at != toks.len() {
            return Err(format!("#if {text}: trailing {:?}", toks[at]));
        }
        Ok(v)
    }

    fn cond_or(&self, t: &[String], at: &mut usize) -> Result<bool, String> {
        let mut v = self.cond_and(t, at)?;
        while t.get(*at).map(|s| s == "||").unwrap_or(false) {
            *at += 1;
            let r = self.cond_and(t, at)?;
            v = v || r;
        }
        Ok(v)
    }

    fn cond_and(&self, t: &[String], at: &mut usize) -> Result<bool, String> {
        let mut v = self.cond_unary(t, at)?;
        while t.get(*at).map(|s| s == "&&").unwrap_or(false) {
            *at += 1;
            let r = self.cond_unary(t, at)?;
            v = v && r;
        }
        Ok(v)
    }

    fn cond_unary(&self, t: &[String], at: &mut usize) -> Result<bool, String> {
        match t.get(*at).map(|s| s.as_str()) {
            Some("!") => {
                *at += 1;
                Ok(!self.cond_unary(t, at)?)
            }
            Some("(") => {
                *at += 1;
                let v = self.cond_or(t, at)?;
                if t.get(*at).map(|s| s != ")").unwrap_or(true) {
                    return Err("#if: unbalanced parenthesis".to_string());
                }
                *at += 1;
                Ok(v)
            }
            Some("true") => {
                *at += 1;
                Ok(true)
            }
            Some("false") => {
                *at += 1;
                Ok(false)
            }
            Some(name) => {
                let name = name.to_string();
                *at += 1;
                Ok(self.defines.iter().any(|d| *d == name))
            }
            None => Err("#if: expected a symbol".to_string()),
        }
    }

    fn ident_text(&mut self) -> String {
        let start = self.i;
        while is_ident_part(self.peek()) {
            self.bump();
        }
        String::from_utf8_lossy(&self.b[start..self.i]).into_owned()
    }

    /// Integers and reals, held as written.
    ///
    /// The text is kept rather than parsed for the reason
    /// [`crate::json`] keeps numbers as text: the binder decides what type a
    /// literal has, and that decision depends on the suffix, the radix and
    /// where it appears. Parsing to i64 here would lose `0x8000000000000000`.
    fn number(&mut self) -> Tok {
        let start = self.i;
        let mut real = false;
        if self.peek() == b'0' && matches!(self.peek_at(1), b'x' | b'X' | b'b' | b'B') {
            self.bump();
            self.bump();
            while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
                self.bump();
            }
        } else {
            while self.peek().is_ascii_digit() || self.peek() == b'_' {
                self.bump();
            }
            if self.peek() == b'.' && self.peek_at(1).is_ascii_digit() {
                real = true;
                self.bump();
                while self.peek().is_ascii_digit() || self.peek() == b'_' {
                    self.bump();
                }
            }
            if matches!(self.peek(), b'e' | b'E') {
                real = true;
                self.bump();
                if matches!(self.peek(), b'+' | b'-') {
                    self.bump();
                }
                while self.peek().is_ascii_digit() {
                    self.bump();
                }
            }
        }
        // The suffix is part of the literal: 1u, 1L, 1ul, 1f, 1d, 1m.
        while matches!(
            self.peek(),
            b'u' | b'U' | b'l' | b'L' | b'f' | b'F' | b'd' | b'D' | b'm' | b'M'
        ) {
            if matches!(self.peek(), b'f' | b'F' | b'd' | b'D' | b'm' | b'M') {
                real = true;
            }
            self.bump();
        }
        let text = String::from_utf8_lossy(&self.b[start..self.i]).into_owned();
        if real {
            Tok::Real(text)
        } else {
            Tok::Int(text)
        }
    }

    fn escape(&mut self) -> Result<char, String> {
        let (l, c) = (self.line, self.col);
        self.bump(); // the backslash
        let e = self.bump();
        Ok(match e {
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'0' => '\0',
            b'a' => '\u{7}',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'v' => '\u{b}',
            b'\\' => '\\',
            b'\'' => '\'',
            b'"' => '"',
            b'u' | b'x' => {
                let mut v: u32 = 0;
                let mut n = 0;
                while n < 4 && self.peek().is_ascii_hexdigit() {
                    v = v * 16 + (self.peek() as char).to_digit(16).unwrap();
                    self.bump();
                    n += 1;
                }
                char::from_u32(v).ok_or_else(|| format!("{l}:{c}: \\u{v:04x} is not a character"))?
            }
            b'U' => {
                let mut v: u32 = 0;
                let mut n = 0;
                while n < 8 && self.peek().is_ascii_hexdigit() {
                    v = v * 16 + (self.peek() as char).to_digit(16).unwrap();
                    self.bump();
                    n += 1;
                }
                char::from_u32(v).ok_or_else(|| format!("{l}:{c}: \\U{v:08x} is not a character"))?
            }
            other => return Err(format!("{l}:{c}: \\{} is not an escape", other as char)),
        })
    }

    fn string(&mut self) -> Result<Tok, String> {
        let (l, c) = (self.line, self.col);
        self.bump(); // opening quote
        let mut s = String::new();
        loop {
            if self.i >= self.b.len() || self.peek() == b'\n' {
                return Err(format!("{l}:{c}: unterminated string"));
            }
            if self.peek() == b'"' {
                self.bump();
                return Ok(Tok::Str(s));
            }
            if self.peek() == b'\\' {
                s.push(self.escape()?);
                continue;
            }
            s.push(self.utf8_char());
        }
    }

    /// `@"..."`: no escapes, `""` is one quote, newlines are content.
    fn verbatim_string(&mut self) -> Result<Tok, String> {
        let (l, c) = (self.line, self.col);
        self.bump(); // opening quote
        let mut s = String::new();
        loop {
            if self.i >= self.b.len() {
                return Err(format!("{l}:{c}: unterminated @\"\" string"));
            }
            if self.peek() == b'"' {
                if self.peek_at(1) == b'"' {
                    self.bump();
                    self.bump();
                    s.push('"');
                    continue;
                }
                self.bump();
                return Ok(Tok::Str(s));
            }
            s.push(self.utf8_char());
        }
    }

    /// `$"a{b}c"`, with the holes kept as SOURCE TEXT.
    ///
    /// A hole is an expression, so lexing it here would mean the lexer owned a
    /// parser. Instead the brace depth is tracked, the text between braces is
    /// captured, and the parser lexes and parses each hole when it reaches it.
    /// `{{` is a literal brace and never opens a hole.
    fn interpolated(&mut self, verbatim: bool) -> Result<Tok, String> {
        let (l, c) = (self.line, self.col);
        self.bump(); // opening quote
        let mut parts = vec![String::new()];
        let mut holes: Vec<String> = Vec::new();
        loop {
            if self.i >= self.b.len() || (!verbatim && self.peek() == b'\n') {
                return Err(format!("{l}:{c}: unterminated $\"\" string"));
            }
            match self.peek() {
                b'"' if verbatim && self.peek_at(1) == b'"' => {
                    self.bump();
                    self.bump();
                    parts.last_mut().unwrap().push('"');
                }
                b'"' => {
                    self.bump();
                    return Ok(Tok::Interp { parts, holes });
                }
                b'{' if self.peek_at(1) == b'{' => {
                    self.bump();
                    self.bump();
                    parts.last_mut().unwrap().push('{');
                }
                b'}' if self.peek_at(1) == b'}' => {
                    self.bump();
                    self.bump();
                    parts.last_mut().unwrap().push('}');
                }
                b'{' => {
                    self.bump();
                    let start = self.i;
                    let mut depth = 1;
                    // Balanced to the matching brace, with strings inside it
                    // skipped whole: `$"{f("}")}"` is legal and the quote is
                    // not a terminator.
                    while depth > 0 {
                        if self.i >= self.b.len() {
                            return Err(format!("{l}:{c}: unterminated interpolation hole"));
                        }
                        match self.peek() {
                            b'{' => {
                                depth += 1;
                                self.bump();
                            }
                            b'}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                                self.bump();
                            }
                            b'"' => {
                                self.bump();
                                while self.i < self.b.len() && self.peek() != b'"' {
                                    if self.peek() == b'\\' {
                                        self.bump();
                                    }
                                    self.bump();
                                }
                                self.bump();
                            }
                            _ => {
                                self.bump();
                            }
                        }
                    }
                    let text = String::from_utf8_lossy(&self.b[start..self.i]).into_owned();
                    self.bump(); // the closing brace
                    // `{x,5:F2}` — alignment and format are dropped, which is
                    // a stated limit rather than an oversight: they change the
                    // formatting call, not the expression.
                    let expr = text
                        .split_once(':')
                        .map(|(e, _)| e)
                        .unwrap_or(&text)
                        .to_string();
                    holes.push(expr);
                    parts.push(String::new());
                }
                b'\\' if !verbatim => {
                    let ch = self.escape()?;
                    parts.last_mut().unwrap().push(ch);
                }
                _ => {
                    let ch = self.utf8_char();
                    parts.last_mut().unwrap().push(ch);
                }
            }
        }
    }

    fn character(&mut self) -> Result<Tok, String> {
        let (l, c) = (self.line, self.col);
        self.bump(); // opening quote
        let ch = if self.peek() == b'\\' {
            self.escape()?
        } else {
            self.utf8_char()
        };
        if self.peek() != b'\'' {
            return Err(format!("{l}:{c}: unterminated character literal"));
        }
        self.bump();
        Ok(Tok::Char(ch))
    }

    /// One character, decoded from UTF-8.
    ///
    /// Byte-at-a-time would split a multi-byte character into replacement
    /// characters inside a string literal, and a string literal is content
    /// that ends up in the output.
    fn utf8_char(&mut self) -> char {
        let first = self.peek();
        let n = if first < 0x80 {
            1
        } else if first >> 5 == 0b110 {
            2
        } else if first >> 4 == 0b1110 {
            3
        } else if first >> 3 == 0b11110 {
            4
        } else {
            1
        };
        let end = (self.i + n).min(self.b.len());
        let s = String::from_utf8_lossy(&self.b[self.i..end]).into_owned();
        for _ in 0..(end - self.i) {
            self.bump();
        }
        s.chars().next().unwrap_or('\u{fffd}')
    }
}

/// A `#if` expression's tokens: names, operators and parentheses.
fn cond_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '&' || c == '|' {
            if b.get(i + 1) == Some(&c) {
                out.push(format!("{c}{c}"));
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if c == '!' || c == '(' || c == ')' {
            out.push(c.to_string());
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        out.push(b[start..i].iter().collect());
    }
    out
}

fn is_ident_start(c: u8) -> bool {
    c == b'_' || c.is_ascii_alphabetic() || c >= 0x80
}

fn is_ident_part(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    fn names(src: &str, defs: &[&str]) -> Vec<String> {
        let d: Vec<String> = defs.iter().map(|s| s.to_string()).collect();
        lex_with(src, &d)
            .unwrap()
            .into_iter()
            .filter_map(|t| match t.tok {
                Tok::Ident(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_if_keeps_only_the_branch_the_build_asked_for() {
        let src = "#if DEBUG\nloud\n#else\nquiet\n#endif\n";
        assert_eq!(names(src, &["DEBUG"]), vec!["loud"]);
        assert_eq!(names(src, &[]), vec!["quiet"]);
    }

    #[test]
    fn an_elif_chain_takes_the_first_true_branch_only() {
        let src = "#if A\na\n#elif B\nb\n#elif C\nc\n#else\nd\n#endif\n";
        assert_eq!(names(src, &["B", "C"]), vec!["b"]);
        assert_eq!(names(src, &["C"]), vec!["c"]);
        assert_eq!(names(src, &[]), vec!["d"]);
        assert_eq!(names(src, &["A", "B"]), vec!["a"]);
    }

    #[test]
    fn a_nested_if_inside_a_dead_branch_does_not_reopen_it() {
        // The reason a dead branch is skipped a character at a time rather
        // than by searching for `#endif`: the inner `#endif` here would
        // otherwise close the outer group.
        let src = "#if A\n#if B\nx\n#endif\ny\n#endif\nz\n";
        assert_eq!(names(src, &["B"]), vec!["z"]);
        assert_eq!(names(src, &["A", "B"]), vec!["x", "y", "z"]);
        assert_eq!(names(src, &["A"]), vec!["y", "z"]);
    }

    #[test]
    fn the_condition_grammar_is_and_or_not_and_parentheses() {
        let src = "#if (A || B) && !C\nyes\n#endif\n";
        assert_eq!(names(src, &["A"]), vec!["yes"]);
        assert_eq!(names(src, &["B"]), vec!["yes"]);
        assert_eq!(names(src, &["A", "C"]), Vec::<String>::new());
        assert_eq!(names(src, &[]), Vec::<String>::new());
    }

    #[test]
    fn true_and_false_are_literals_not_symbols() {
        assert_eq!(names("#if true\na\n#endif\n", &[]), vec!["a"]);
        assert_eq!(names("#if false\na\n#endif\n", &[]), Vec::<String>::new());
    }

    #[test]
    fn define_and_undef_change_what_follows_them() {
        let src = "#define X\n#if X\na\n#endif\n#undef X\n#if X\nb\n#endif\n";
        assert_eq!(names(src, &[]), vec!["a"]);
    }

    #[test]
    fn a_define_in_a_dead_branch_does_not_happen() {
        let src = "#if false\n#define X\n#endif\n#if X\na\n#endif\n";
        assert_eq!(names(src, &[]), Vec::<String>::new());
    }

    #[test]
    fn error_is_reported_and_an_unreached_error_is_not() {
        let e = lex("#if true\n#error build is wrong\n#endif\n").unwrap_err();
        assert!(e.contains("#error build is wrong"), "{e}");
        lex("#if false\n#error build is wrong\n#endif\n").unwrap();
    }

    #[test]
    fn region_and_pragma_are_ignored_but_an_unknown_directive_is_refused() {
        assert_eq!(
            names("#region R\na\n#pragma warning disable\n#endregion\n", &[]),
            vec!["a"]
        );
        let e = lex("#nonsense\n").unwrap_err();
        assert!(e.contains("#nonsense"), "{e}");
    }

    #[test]
    fn an_unbalanced_group_is_reported_rather_than_assumed() {
        assert!(lex("#endif\n").unwrap_err().contains("#endif without #if"));
        assert!(lex("#else\n").unwrap_err().contains("#else without #if"));
    }

    #[test]
    fn a_hash_that_is_not_at_the_start_of_a_line_is_not_a_directive() {
        // A `#` with a token before it on the line is punctuation, which no
        // C# grammar rule accepts - the parser refuses it, the lexer does not
        // silently skip the rest of the line.
        let t = kinds("a #if B\n");
        assert_eq!(t[0], Tok::Ident("a".into()));
        assert_eq!(t[1], Tok::Punct("#".into()));
    }

    #[test]
    fn a_keyword_is_not_an_identifier_but_var_is() {
        let t = kinds("class var");
        assert_eq!(t[0], Tok::Keyword("class".into()));
        // `var` is contextual: the parser decides, not the lexer.
        assert_eq!(t[1], Tok::Ident("var".into()));
    }

    #[test]
    fn an_at_sign_makes_a_keyword_an_identifier() {
        assert_eq!(kinds("@class")[0], Tok::Ident("class".into()));
    }

    #[test]
    fn two_closing_angles_stay_two_tokens() {
        // `List<List<int>>`. A lexer that produced `>>` here would make the
        // parser un-merge it, which is how nested generics get broken.
        let t = kinds("a>>b");
        assert_eq!(t[1], Tok::Punct(">".into()));
        assert_eq!(t[2], Tok::Punct(">".into()));
    }

    #[test]
    fn a_shift_assignment_still_lexes_whole() {
        assert_eq!(kinds("a >>= 1")[1], Tok::Punct(">>=".into()));
    }

    #[test]
    fn numbers_keep_their_text() {
        assert_eq!(kinds("0x8000000000000000")[0], Tok::Int("0x8000000000000000".into()));
        assert_eq!(kinds("1_000")[0], Tok::Int("1_000".into()));
        assert_eq!(kinds("1.5e-3f")[0], Tok::Real("1.5e-3f".into()));
        assert_eq!(kinds("12m")[0], Tok::Int("12m".into()).clone().pipe_real());
    }

    #[test]
    fn strings_and_escapes() {
        assert_eq!(kinds(r#""a\nb""#)[0], Tok::Str("a\nb".into()));
        assert_eq!(kinds(r#"@"a\nb""#)[0], Tok::Str("a\\nb".into()));
        assert_eq!(kinds(r#"@"a""b""#)[0], Tok::Str("a\"b".into()));
        assert_eq!(kinds(r"'A'")[0], Tok::Char('A'));
    }

    #[test]
    fn an_interpolated_string_keeps_its_holes_as_source() {
        let t = kinds(r#"$"a{b + 1}c{d}""#);
        match &t[0] {
            Tok::Interp { parts, holes } => {
                assert_eq!(parts, &["a".to_string(), "c".to_string(), String::new()]);
                assert_eq!(holes, &["b + 1".to_string(), "d".to_string()]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_doubled_brace_is_not_a_hole() {
        let t = kinds(r#"$"{{x}}""#);
        match &t[0] {
            Tok::Interp { parts, holes } => {
                assert!(holes.is_empty(), "{holes:?}");
                assert_eq!(parts, &["{x}".to_string()]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_string_inside_a_hole_does_not_end_the_literal() {
        let t = kinds(r#"$"{f("}")}""#);
        match &t[0] {
            Tok::Interp { holes, .. } => assert_eq!(holes.len(), 1, "{holes:?}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn comments_and_preprocessor_lines_are_trivia() {
        let t = kinds("#if DEBUG\n// x\n#endif\n/* y */ a");
        assert_eq!(t[0], Tok::Ident("a".into()));
    }

    #[test]
    fn a_multibyte_character_survives_a_string() {
        assert_eq!(kinds("\"日本\"")[0], Tok::Str("日本".into()));
    }

    #[test]
    fn an_unterminated_string_is_an_error_with_a_position() {
        let e = lex("\"abc").unwrap_err();
        assert!(e.starts_with("1:1"), "{e}");
    }

    // A helper only this module's tests use: `12m` is a decimal, so the
    // suffix makes it a real.
    trait PipeReal {
        fn pipe_real(self) -> Tok;
    }
    impl PipeReal for Tok {
        fn pipe_real(self) -> Tok {
            match self {
                Tok::Int(t) => Tok::Real(t),
                other => other,
            }
        }
    }
}
