//! C tokens.
//!
//! One token type serves both the preprocessor and the parser, because C has
//! only one lexical grammar and two passes over it. A preprocessing token
//! carries two facts the parser does not care about and the preprocessor cannot
//! work without:
//!
//! - `space_before`, because `#define F(x)` and `#define F (x)` are a
//!   function-like macro and an object-like macro whose body starts with a
//!   parenthesis, and the only difference is a space.
//! - `at_bol`, because a `#` means a directive only at the start of a line.
//!
//! Numbers and string literals are kept as TEXT here and interpreted later.
//! A preprocessing number is deliberately looser than any valid numeric
//! constant - `0x1p-3` and `1.2e+5` have to survive as single tokens through
//! macro expansion, and `1e-` is a pp-number that is not a constant. Deciding
//! that here would mean rejecting a program for something that a macro was
//! about to make valid.
//!
//! Every token carries a location, and a location is a file id plus a line and
//! column rather than a path. Paths are interned once in `Sources`, so a token
//! is cheap to copy and a diagnostic can still name a file.

use std::fmt;

/// Which file a location is in. An index into `Sources`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct FileId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Loc {
    pub file: FileId,
    pub line: u32,
    pub col: u32,
}

impl Loc {
    pub fn new(file: FileId, line: u32, col: u32) -> Loc {
        Loc { file, line, col }
    }
}

/// The files seen so far, so a `Loc` can be printed as a path.
#[derive(Default)]
pub struct Sources {
    names: Vec<String>,
    texts: Vec<String>,
}

impl Sources {
    pub fn add(&mut self, name: impl Into<String>, text: impl Into<String>) -> FileId {
        self.names.push(name.into());
        self.texts.push(text.into());
        FileId((self.names.len() - 1) as u32)
    }

    pub fn name(&self, f: FileId) -> &str {
        self.names.get(f.0 as usize).map(|s| s.as_str()).unwrap_or("<unknown>")
    }

    pub fn text(&self, f: FileId) -> &str {
        self.texts.get(f.0 as usize).map(|s| s.as_str()).unwrap_or("")
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// `path:line:col`, for a diagnostic.
    pub fn where_is(&self, l: Loc) -> String {
        format!("{}:{}:{}", self.name(l.file), l.line, l.col)
    }

    /// The source line a location sits on, for showing under a diagnostic.
    pub fn line_text(&self, l: Loc) -> &str {
        self.text(l.file)
            .lines()
            .nth(l.line.saturating_sub(1) as usize)
            .unwrap_or("")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An identifier or a keyword. Which of the two is decided after
    /// preprocessing, because `if` is an identifier to a macro and a keyword to
    /// the parser.
    Ident,
    /// A preprocessing number, uninterpreted.
    Number,
    /// A character constant, including its quotes and any prefix.
    Char,
    /// A string literal, including its quotes and any prefix.
    Str,
    Punct,
    /// End of a logical line. Produced only in preprocessing mode, where a
    /// directive ends at a newline; the parser never sees one.
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    pub text: String,
    pub loc: Loc,
    pub space_before: bool,
    pub at_bol: bool,
    /// Macro names this token was produced by expanding. A macro is not
    /// expanded again inside its own expansion, and the set travels with the
    /// token because the rule is per token and not per expansion - C11
    /// 6.10.3.4. Empty for anything read from a file.
    pub no_expand: Vec<String>,
}

impl Token {
    pub fn is_punct(&self, s: &str) -> bool {
        self.kind == Kind::Punct && self.text == s
    }

    pub fn is_ident(&self, s: &str) -> bool {
        self.kind == Kind::Ident && self.text == s
    }

    pub fn eof(loc: Loc) -> Token {
        Token {
            kind: Kind::Eof,
            text: String::new(),
            loc,
            space_before: true,
            at_bol: true,
            no_expand: Vec::new(),
        }
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::Eof => f.write_str("end of file"),
            Kind::Newline => f.write_str("end of line"),
            _ => write!(f, "`{}`", self.text),
        }
    }
}

/// Every C punctuator, longest first. Order is the whole correctness of
/// punctuator lexing: `>>=` must be tried before `>>`, which must be tried
/// before `>`, or `a >>= b` lexes as `a > >= b` and the error lands nowhere
/// near the cause.
const PUNCT: &[&str] = &[
    "...", "<<=", ">>=", "->", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "*=",
    "/=", "%=", "+=", "-=", "&=", "^=", "|=", "##", "<:", ":>", "<%", "%>", "%:", "[", "]", "(",
    ")", "{", "}", ".", "&", "*", "+", "-", "~", "!", "/", "%", "<", ">", "^", "|", "?", ":", ";",
    "=", ",", "#",
];

/// The punctuators C++ adds, in the same longest-first order.
///
/// A SEPARATE TABLE RATHER THAN THREE MORE ENTRIES IN THE ONE ABOVE. None of
/// these can appear in valid C, so merging them would be safe in theory - and
/// the C compiler is the thing that builds libuv and passes its test suite,
/// which is not a thing to put at risk for three strings. The dialect is a
/// parameter, so the C path lexes exactly the bytes it lexed before.
const PUNCT_CXX: &[&str] = &[
    "...", "<<=", ">>=", "->*", "...", "<=>", "->", ".*", "::", "++", "--", "<<", ">>", "<=",
    ">=", "==", "!=", "&&", "||", "*=", "/=", "%=", "+=", "-=", "&=", "^=", "|=", "##", "<:",
    ":>", "<%", "%>", "%:", "[", "]", "(", ")", "{", "}", ".", "&", "*", "+", "-", "~", "!",
    "/", "%", "<", ">", "^", "|", "?", ":", ";", "=", ",", "#",
];

/// Which language's lexical grammar to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialect {
    C,
    Cxx,
}

// Clone, because G-39 keeps a LIST of these: an error that stops the parse is
// also the error already in the list, and handing it back costs a copy of a
// string rather than a lifetime on the parser.
#[derive(Clone, Debug)]
pub struct Error {
    pub loc: Loc,
    pub message: String,
}

struct Lexer<'a> {
    src: &'a [u8],
    file: FileId,
    i: usize,
    line: u32,
    col: u32,
    dialect: Dialect,
}

/// Tokenise one file into preprocessing tokens, newlines included.
pub fn tokenise(file: FileId, text: &str) -> Result<Vec<Token>, Error> {
    tokenise_as(file, text, Dialect::C)
}

/// The same, for a named dialect.
pub fn tokenise_as(file: FileId, text: &str, dialect: Dialect) -> Result<Vec<Token>, Error> {
    let mut lx = Lexer { src: text.as_bytes(), file, i: 0, line: 1, col: 1, dialect };
    lx.run()
}

impl<'a> Lexer<'a> {
    fn loc(&self) -> Loc {
        Loc::new(self.file, self.line, self.col)
    }

    fn peek(&self) -> u8 {
        *self.src.get(self.i).unwrap_or(&0)
    }

    fn at(&self, n: usize) -> u8 {
        *self.src.get(self.i + n).unwrap_or(&0)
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

    /// ONE CHARACTER OF SOURCE, NOT ONE BYTE - and the difference corrupted
    /// every string literal with a non-ASCII byte in it.
    ///
    /// A token's text is a Rust `String`, so `text.push(byte as char)` makes
    /// a Unicode scalar out of the byte's VALUE and the string then encodes
    /// it as UTF-8 on the way out. For `0xC3` that is two bytes, `c3 83`. So
    /// a nine-character, ten-byte `"stra<U+00DF>e.de"` came out thirteen
    /// bytes, `73 74 72 61 c3 83 c2 9f 65 2e 64 65 00`, where gcc gives
    /// `73 74 72 61 c3 9f 65 2e 64 65 00`. Every byte above 0x7F was written
    /// twice - mojibake - and a program printing such a string printed
    /// rubbish while compiling without a word.
    ///
    /// LIBUV'S OWN TEST SUITE IS WHAT FOUND IT, which is the argument for
    /// running somebody else's suite in one sentence. `idna_toascii` asked
    /// for that domain encoded and got a 19-byte answer where 17 is right;
    /// `wtf8` measured a UTF-16 length of 34 for a buffer of 32. Both were
    /// this doubling, two code points deep inside somebody else's library,
    /// and no program in this tree had ever put a non-ASCII byte in a
    /// literal.
    ///
    /// A BYTE THAT IS NO PART OF A CHARACTER IS CARRIED, NOT REFUSED. Source
    /// that is not valid UTF-8 exists, and this lexer tokenises the WHOLE
    /// file before any `#if` runs - see the note on `$` below - so a literal
    /// in a branch the program never takes would otherwise stop the compile.
    /// Such a byte becomes `U+E0xx` in the private use area, which
    /// `cc::parse::string_bytes` turns back into the one byte it came from.
    /// Nothing else in C can produce a private-use character, so the mapping
    /// is unambiguous; it is a convention between those two functions and
    /// nowhere else.
    fn bump_char(&mut self) -> char {
        let b = self.peek();
        if b < 0x80 {
            return self.bump() as char;
        }
        let n = match b {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        if n > 1 && self.i + n <= self.src.len() {
            if let Ok(t) = std::str::from_utf8(&self.src[self.i..self.i + n]) {
                if let Some(c) = t.chars().next() {
                    for _ in 0..n {
                        self.bump();
                    }
                    return c;
                }
            }
        }
        self.bump();
        char::from_u32(0xe000 + u32::from(b)).unwrap_or(b as char)
    }

    fn starts_with(&self, s: &str) -> bool {
        self.src[self.i.min(self.src.len())..].starts_with(s.as_bytes())
    }

    /// A backslash immediately before a newline splices two physical lines into
    /// one logical line, and it happens before anything else sees the text -
    /// C11 5.1.1.2 phase 2. It can appear in the middle of a token, so this is
    /// checked at every step rather than in a pre-pass over the whole file: a
    /// pre-pass would have to rewrite the text and every location after it.
    fn splice(&mut self) -> bool {
        let mut spliced = false;
        while self.peek() == b'\\' {
            let mut n = 1;
            while self.at(n) == b' ' || self.at(n) == b'\t' || self.at(n) == b'\r' {
                n += 1;
            }
            if self.at(n) != b'\n' {
                break;
            }
            for _ in 0..=n {
                self.bump();
            }
            spliced = true;
        }
        spliced
    }

    fn run(&mut self) -> Result<Vec<Token>, Error> {
        let mut out: Vec<Token> = Vec::new();
        let mut space = false;
        let mut bol = true;

        loop {
            self.splice();
            let c = self.peek();
            if c == 0 && self.i >= self.src.len() {
                if !bol {
                    out.push(self.make(Kind::Newline, "\n".into(), self.loc(), space, false));
                }
                out.push(Token::eof(self.loc()));
                return Ok(out);
            }

            // Whitespace, comments and newlines.
            if c == b'\n' {
                let loc = self.loc();
                self.bump();
                out.push(self.make(Kind::Newline, "\n".into(), loc, space, bol));
                space = false;
                bol = true;
                continue;
            }
            if c == b' ' || c == b'\t' || c == b'\r' || c == 0x0b || c == 0x0c {
                self.bump();
                space = true;
                continue;
            }
            if self.starts_with("/*") {
                let start = self.loc();
                self.bump();
                self.bump();
                loop {
                    self.splice();
                    if self.i >= self.src.len() {
                        return Err(Error {
                            loc: start,
                            message: "unterminated /* comment".into(),
                        });
                    }
                    if self.starts_with("*/") {
                        self.bump();
                        self.bump();
                        break;
                    }
                    self.bump();
                }
                space = true;
                continue;
            }
            if self.starts_with("//") {
                while self.i < self.src.len() && self.peek() != b'\n' {
                    // A spliced line continues a // comment, which is why this
                    // cannot just scan to the next '\n' in the raw bytes.
                    if self.peek() == b'\\' && self.splice() {
                        continue;
                    }
                    self.bump();
                }
                space = true;
                continue;
            }

            let loc = self.loc();
            let was_bol = bol;
            let had_space = space;
            space = false;
            bol = false;

            // A number: a digit, or a period followed by a digit.
            if c.is_ascii_digit() || (c == b'.' && self.at(1).is_ascii_digit()) {
                let text = self.pp_number();
                out.push(self.make(Kind::Number, text, loc, had_space, was_bol));
                continue;
            }

            // A RAW STRING, `R"delim(...)delim"`, whose body is not scanned
            // for escapes or quotes at all. It has to be recognised before the
            // ordinary identifier path, because `R` is an identifier character.
            if self.dialect == Dialect::Cxx {
                if let Some(t) = self.raw_string(loc, had_space, was_bol)? {
                    out.push(t);
                    continue;
                }
            }
            // An identifier, or a prefixed character or string literal. The
            // prefix cases have to be tried first: `L"x"` is one token, not an
            // identifier followed by a string.
            if is_ident_start(c) {
                if let Some(n) = self.literal_prefix() {
                    let quote = self.at(n);
                    let mut text = String::new();
                    for _ in 0..n {
                        text.push(self.bump() as char);
                    }
                    let body = self.quoted(quote)?;
                    text.push_str(&body);
                    let kind = if quote == b'"' { Kind::Str } else { Kind::Char };
                    out.push(self.make(kind, text, loc, had_space, was_bol));
                    continue;
                }
                let mut text = String::new();
                while is_ident_cont(self.peek()) || (self.peek() == b'\\' && self.splice()) {
                    if !is_ident_cont(self.peek()) {
                        continue;
                    }
                    text.push(self.bump_char());
                }
                out.push(self.make(Kind::Ident, text, loc, had_space, was_bol));
                continue;
            }

            if c == b'"' || c == b'\'' {
                let text = self.quoted(c)?;
                let kind = if c == b'"' { Kind::Str } else { Kind::Char };
                out.push(self.make(kind, text, loc, had_space, was_bol));
                continue;
            }

            let table = match self.dialect {
                Dialect::C => PUNCT,
                Dialect::Cxx => PUNCT_CXX,
            };
            if let Some(p) = table.iter().find(|p| self.starts_with(p)) {
                for _ in 0..p.len() {
                    self.bump();
                }
                // The digraphs are spelled differently and mean exactly the
                // same thing, so they are normalised here rather than carried
                // through the parser - C11 6.4.6p3.
                let text = match *p {
                    "<:" => "[",
                    ":>" => "]",
                    "<%" => "{",
                    "%>" => "}",
                    "%:" => "#",
                    other => other,
                };
                out.push(self.make(Kind::Punct, text.into(), loc, had_space, was_bol));
                continue;
            }

            // Not a token C recognises. Refusing is right: a stray byte that
            // silently vanished here would change the program.
            let ch = self.bump();
            return Err(Error {
                loc,
                message: format!("stray `{}` in program", ch as char),
            });
        }
    }

    fn make(&self, kind: Kind, text: String, loc: Loc, space_before: bool, at_bol: bool) -> Token {
        Token { kind, text, loc, space_before, at_bol, no_expand: Vec::new() }
    }

    /// `R"delim(anything at all)delim"`, if one starts here.
    ///
    /// The delimiter exists so the body can contain a quote, a backslash or
    /// `)` - which is the entire point of the form, and why the body is copied
    /// byte for byte rather than going through `quoted`.
    fn raw_string(
        &mut self,
        loc: Loc,
        space: bool,
        bol: bool,
    ) -> Result<Option<Token>, Error> {
        // `R"`, or one of the encoding prefixes followed by `R"`.
        let mut n = 0usize;
        for p in ["u8R", "uR", "UR", "LR", "R"] {
            if self.src[self.i..].starts_with(p.as_bytes()) && self.at(p.len()) == b'"' {
                n = p.len();
                break;
            }
        }
        if n == 0 {
            return Ok(None);
        }
        let mut text = String::new();
        for _ in 0..=n {
            text.push(self.bump() as char); // the prefix and the quote
        }
        let mut delim = String::new();
        while self.i < self.src.len() && self.peek() != b'(' {
            delim.push(self.bump() as char);
        }
        if self.i >= self.src.len() {
            return Err(Error { loc, message: "unterminated raw string delimiter".into() });
        }
        text.push(self.bump() as char); // the `(`
        let close = format!("){delim}\"");
        loop {
            if self.i >= self.src.len() {
                return Err(Error { loc, message: "unterminated raw string".into() });
            }
            if self.starts_with(&close) {
                for _ in 0..close.len() {
                    text.push(self.bump() as char);
                }
                return Ok(Some(self.make(Kind::Str, text, loc, space, bol)));
            }
            // A newline inside a raw string is part of it, and `bump` keeps the
            // line count right.
            text.push(self.bump() as char);
        }
    }

    /// `u8`, `u`, `U`, `L` before a quote. Returns the prefix length.
    fn literal_prefix(&self) -> Option<usize> {
        let two = [self.peek(), self.at(1)];
        if &two == b"u8" && (self.at(2) == b'"') {
            return Some(2);
        }
        if matches!(self.peek(), b'u' | b'U' | b'L') && matches!(self.at(1), b'"' | b'\'') {
            return Some(1);
        }
        None
    }

    /// A preprocessing number - C11 6.4.8. Looser than a numeric constant on
    /// purpose: see this module's header.
    fn pp_number(&mut self) -> String {
        let mut text = String::new();
        text.push(self.bump() as char);
        loop {
            self.splice();
            let c = self.peek();
            if matches!(c, b'e' | b'E' | b'p' | b'P') && matches!(self.at(1), b'+' | b'-') {
                text.push(self.bump() as char);
                text.push(self.bump() as char);
                continue;
            }
            if c.is_ascii_alphanumeric() || c == b'.' || c == b'_' {
                text.push(self.bump() as char);
                continue;
            }
            return text;
        }
    }

    /// A quoted literal with its quotes kept. Escapes are not interpreted here,
    /// only skipped, so that the text can be re-emitted exactly - which `#`
    /// stringisation needs.
    ///
    /// AN UNTERMINATED LITERAL IS NOT AN ERROR HERE, and that is deliberate.
    /// The whole file is tokenised before any directive runs, so an error at
    /// this point would be an error inside `#if 0` - and real headers put prose
    /// in there:
    ///
    ///     #if 0
    ///     this doesn't parse, and that's the point
    ///     #endif
    ///
    /// An apostrophe in a skipped block must not break the build, which is why
    /// gcc and clang both make this a warning rather than an error. So the
    /// partial token is returned and `unterminated` reports it later, when the
    /// preprocessor knows whether the token is live.
    fn quoted(&mut self, quote: u8) -> Result<String, Error> {
        let mut text = String::new();
        text.push(self.bump() as char); // the opening quote
        loop {
            self.splice();
            if self.i >= self.src.len() || self.peek() == b'\n' {
                return Ok(text);
            }
            let c = self.peek();
            text.push(self.bump_char());
            if c == b'\\' {
                self.splice();
                if self.i < self.src.len() {
                    text.push(self.bump_char());
                }
                continue;
            }
            if c == quote {
                return Ok(text);
            }
        }
    }
}

/// Was this literal left unclosed by the end of its line?
///
/// The lexer does not refuse one, because it cannot yet know whether the token
/// is inside `#if 0`. Whoever is about to use the token does know, and must ask:
/// a `"` that silently swallowed the rest of a line would turn
/// `printf("hello);` into a string literal and compile it.
pub fn unterminated(t: &Token) -> bool {
    let quote = match t.kind {
        Kind::Str => '"',
        Kind::Char => '\'',
        _ => return false,
    };
    // `L"x"` has a prefix, so count from the opening quote rather than the
    // start of the text.
    let open = match t.text.find(quote) {
        Some(i) => i,
        None => return true,
    };
    t.text.len() <= open + 1 || !t.text.ends_with(quote)
}

/// `$` is an identifier character, which is a GNU extension and not optional.
///
/// libuv's `src/unix/core.c` contains
///
///     extern int close$NOCANCEL(int);
///
/// - a Darwin symbol name. Refusing it stopped that unit at the lexer. It sits
/// inside a `#if defined(__APPLE__)` branch that this compiler never takes,
/// which does not help: the whole file is tokenised before any directive runs,
/// so a token that cannot be lexed cannot be hidden by a conditional. That is
/// the third thing this decision has cost, after unterminated literals and
/// prose inside `#if 0`, and it is still the right decision - a lexer that
/// re-ran per conditional branch would re-lex most headers many times.
pub fn is_ident_start(c: u8) -> bool {
    c == b'_' || c == b'$' || c.is_ascii_alphabetic() || c >= 0x80
}

pub fn is_ident_cont(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(text: &str) -> Vec<Token> {
        tokenise(FileId(0), text).expect("should lex")
    }

    fn kinds(text: &str) -> Vec<(Kind, String)> {
        lex(text)
            .into_iter()
            .filter(|t| t.kind != Kind::Eof && t.kind != Kind::Newline)
            .map(|t| (t.kind, t.text))
            .collect()
    }

    #[test]
    fn punctuators_are_longest_match() {
        assert_eq!(
            kinds("a >>= b"),
            vec![
                (Kind::Ident, "a".into()),
                (Kind::Punct, ">>=".into()),
                (Kind::Ident, "b".into())
            ]
        );
    }

    #[test]
    fn a_line_splice_joins_a_token() {
        // The classic: a macro body continued mid-identifier.
        assert_eq!(kinds("ab\\\ncd"), vec![(Kind::Ident, "abcd".into())]);
    }

    #[test]
    fn a_splice_with_trailing_space_still_splices() {
        // Not strictly conforming, and every real compiler accepts it with a
        // warning. Real headers contain it.
        assert_eq!(kinds("ab\\   \ncd"), vec![(Kind::Ident, "abcd".into())]);
    }

    #[test]
    fn pp_numbers_keep_exponent_signs() {
        assert_eq!(kinds("1.2e+5"), vec![(Kind::Number, "1.2e+5".into())]);
        assert_eq!(kinds("0x1p-3"), vec![(Kind::Number, "0x1p-3".into())]);
    }

    #[test]
    fn a_pp_number_may_not_be_a_constant() {
        // `1e-` is a pp-number. Rejecting it here would reject a program a
        // macro was about to make valid.
        assert_eq!(kinds("1e-"), vec![(Kind::Number, "1e-".into())]);
    }

    #[test]
    fn space_before_distinguishes_the_two_define_forms() {
        let t = lex("#define F(x) x");
        let paren = t.iter().find(|t| t.is_punct("(")).unwrap();
        assert!(!paren.space_before, "F(x) is function-like");
        let t = lex("#define F (x) x");
        let paren = t.iter().find(|t| t.is_punct("(")).unwrap();
        assert!(paren.space_before, "F (x) is object-like");
    }

    #[test]
    fn hash_is_only_a_directive_at_the_start_of_a_line() {
        let t = lex("  # define X 1");
        let hash = t.iter().find(|t| t.is_punct("#")).unwrap();
        assert!(hash.at_bol, "leading whitespace does not stop a directive");
        let t = lex("a # b");
        let hash = t.iter().find(|t| t.is_punct("#")).unwrap();
        assert!(!hash.at_bol);
    }

    #[test]
    fn comments_are_whitespace_and_leave_a_space() {
        let t = lex("a/*x*/b");
        let b = t.iter().find(|t| t.is_ident("b")).unwrap();
        assert!(b.space_before, "a comment separates tokens");
    }

    #[test]
    fn a_line_comment_continues_across_a_splice() {
        // `// comment \` swallows the next line. Getting this wrong silently
        // compiles code the author commented out.
        assert_eq!(kinds("// one \\\ntwo\nthree"), vec![(Kind::Ident, "three".into())]);
    }

    #[test]
    fn prefixed_literals_are_one_token() {
        assert_eq!(kinds("L\"x\""), vec![(Kind::Str, "L\"x\"".into())]);
        assert_eq!(kinds("u8\"x\""), vec![(Kind::Str, "u8\"x\"".into())]);
        assert_eq!(kinds("u'x'"), vec![(Kind::Char, "u'x'".into())]);
    }

    #[test]
    fn an_escaped_quote_does_not_end_a_string() {
        assert_eq!(kinds(r#""a\"b""#), vec![(Kind::Str, r#""a\"b""#.into())]);
    }

    #[test]
    fn digraphs_normalise() {
        assert_eq!(
            kinds("a<:1:>"),
            vec![
                (Kind::Ident, "a".into()),
                (Kind::Punct, "[".into()),
                (Kind::Number, "1".into()),
                (Kind::Punct, "]".into())
            ]
        );
    }

    #[test]
    fn an_unterminated_comment_is_refused() {
        // A comment runs to `*/` across any number of lines, so there is no
        // line at which it could be "probably fine" - it has eaten the rest of
        // the file either way.
        assert!(tokenise(FileId(0), "/* no end").is_err());
    }

    #[test]
    fn an_unterminated_literal_is_reported_but_not_refused_here() {
        // It must survive lexing, because the whole file is tokenised before
        // `#if 0` can hide it - and it must be detectable, because a stray
        // quote in live code would otherwise compile.
        let t = lex("\"no end");
        assert!(unterminated(&t[0]), "the string must be flagged");
        let t = lex("'");
        assert!(unterminated(&t[0]), "the character constant must be flagged");
        let t = lex("\"closed\"");
        assert!(!unterminated(&t[0]));
        let t = lex("L\"closed\"");
        assert!(!unterminated(&t[0]), "a prefix must not confuse the check");
    }

    #[test]
    fn a_stray_byte_is_an_error_rather_than_dropped() {
        let e = tokenise(FileId(0), "int x = 1; @").unwrap_err();
        assert!(e.message.contains('@'));
    }

    #[test]
    fn locations_survive_splices_and_comments() {
        let t = lex("a\n/* two\n   lines */\nb");
        let b = t.iter().find(|t| t.is_ident("b")).unwrap();
        assert_eq!(b.loc.line, 4, "a multi-line comment advances the line");
    }
}
