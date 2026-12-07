//! The tokens the small front ends share.
//!
//! [`crate::java`], [`crate::kotlin`], [`crate::go`], [`crate::rustfe`] and
//! [`crate::swift`] each read a subset small enough that the token grammar is
//! the same for all of them: identifiers, integer and string literals, and
//! punctuation. What differs is WHICH punctuation each language has, so that
//! is a parameter and everything else is shared.
//!
//! Five copies of this would be five things to keep in step for no
//! difference in behaviour - and the first two front ends were already
//! sharing it by one importing the other's, which is worse than either.
//!
//! WHAT IT REFUSES, IT REFUSES BY NAME. A lexer that skips a character it has
//! not been taught reads a different program from the one on the page, and
//! nothing downstream can tell. Each front end therefore declares its own
//! punctuation and gets an error naming the character for anything else.

/// One token.
#[derive(Clone, PartialEq, Debug)]
pub enum Token {
    /// An identifier or a keyword; which it is, is the parser's question.
    Word(String),
    /// A string literal, with its escapes already resolved.
    Str(String),
    /// A one-character literal, with its escape already resolved.
    ///
    /// A TOKEN OF ITS OWN AND NOT A [`Token::Str`] OF LENGTH ONE, because the
    /// two are different types in every language that has both: `'a'` is a
    /// `char` in Rust, a `rune` in Go and a `char` in Java and Kotlin, and
    /// `"a"` is a string in all four. A parser handed a one-character string
    /// could not tell which had been written, so the binder would have to
    /// guess at the type of a literal - and guessing turns `'a' + 1` from 98
    /// into a type error or the other way about, depending which way it
    /// guessed.
    ///
    /// WHAT OPENS ONE IS A PARAMETER: see [`Quotes`]. Python and ArkTS spell
    /// an ordinary string with the same quote.
    Char(char),
    /// An integer literal.
    Int(i32),
    /// A floating-point literal.
    ///
    /// A SECOND TOKEN AND NOT A FLAG ON THE ONE ABOVE, because the two are
    /// different programs from the lexer onwards: `7 / 5` is 1 in every
    /// language here that has integer division and 1.4 in every one of them
    /// written `7.0 / 5.0`, so a parser that could not tell the two literals
    /// apart would have to ask the binder which it had read.
    ///
    /// NOTHING HERE READS AN EXPONENT OR A SUFFIX. `1e9`, `1.5f` and `0x1p3`
    /// are refused by the character that follows the digits rather than read
    /// as something else - the lexer's own rule, and the reason it has one.
    Float(f64),
    /// A punctuation character the caller declared.
    Punct(char),
    /// The end of a logical line. Only [`Layout::Indentation`] emits one.
    Newline,
    /// A block opens: the line is indented further than the one before it.
    ///
    /// THE TOKEN PYTHON HAS AND THE OTHER NINE DO NOT. Every other language
    /// here opens a block with a character the parser can see - `{` - so its
    /// lexer needs no memory. Python's block boundary is the COLUMN the line
    /// starts in, which a character-by-character lexer cannot see without
    /// counting, and the count has to be compared against a stack of the
    /// enclosing blocks' columns. That is the one real difference between
    /// Python's lexer and every other one in this tree.
    Indent,
    /// A block closes. One per level left, so a line that comes out of three
    /// blocks at once produces three.
    Dedent,
}

/// How a language marks where a block begins and ends.
///
/// A PARAMETER FOR THE SAME REASON [`Comments`] IS: the two answers are
/// incompatible rather than a matter of degree. A lexer that counted columns
/// for Java would emit indentation tokens for an indented `if` body that Java
/// marks with braces, and a parser would have to ignore them everywhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// Braces, and whitespace carries nothing. Nine of the ten.
    Braces,
    /// Indentation, with [`Token::Newline`], [`Token::Indent`] and
    /// [`Token::Dedent`] marking the structure. Python.
    Indentation,
}

/// Which comment syntax a language has.
///
/// A PARAMETER AND NOT A CONSTANT, because the two choices CONFLICT. `//`
/// opens a comment in every C-shaped language here and is FLOOR DIVISION in
/// Python, so a lexer that reads `//` as a comment turns `str(7 // 5)` into
/// `str(7` and then refuses the program for an unclosed call - a confusing
/// error about a correct line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Comments {
    /// `//` to the end of the line, and `/* ... */`.
    Slashes,
    /// `#` to the end of the line. `//` is left alone, as two punctuation
    /// characters for the parser to make what it likes of.
    Hash,
}

/// What a SINGLE QUOTE opens in a language.
///
/// A PARAMETER FOR THE SAME REASON [`Comments`] IS, and a sharper one: the
/// three answers are not degrees of the same thing. `'a'` is a character in
/// Go, a string in Python and NOT VALID AT ALL in Swift, where `swiftc`
/// refuses it and says to use double quotes. A lexer that picked one answer
/// for all three would read `'a'` as a string in Go - where it is a `rune`,
/// an integer - or accept a Swift file no Swift compiler takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quotes {
    /// `'` is not read at all, and is refused by name like any other
    /// character the language did not declare. Swift.
    None,
    /// `'a'` is one character: a [`Token::Char`]. Go, Rust, Java, Kotlin, C.
    Char,
    /// `'a'` is a string, exactly as `"a"` is: a [`Token::Str`]. Python and
    /// ArkTS, where the two quotes are interchangeable.
    Str,
}

/// Everything about a language the shared lexer has to be told.
///
/// FIVE PARAMETERS AND NOT FIVE LEXERS. Each field is somewhere two of these
/// ten languages DISAGREE rather than somewhere one of them has more than
/// another, and each disagreement is silent if guessed: `//` divides in one
/// and comments in nine, a column opens a block in one and nothing in nine,
/// `'` opens three different things, and an escape this language does not
/// have must be refused rather than read as the nearest one.
///
/// IT CAME IN AS A STRUCT RATHER THAN MORE ARGUMENTS. The function had four
/// positional parameters before the escapes and the quotes were needed, and
/// six positional parameters of which three are small enums is a call nobody
/// can read - `lex(src, PUNCT, ESC, Quotes::Char, Comments::Slashes,
/// Layout::Braces)` says nothing about which is which.
#[derive(Clone, Copy, Debug)]
pub struct Dialect<'a> {
    /// The punctuation characters this language has. Anything else is
    /// refused by name.
    pub punct: &'a str,
    /// THE LETTERS THAT MAY FOLLOW A BACKSLASH inside a literal, as the
    /// letters themselves: `n` for a newline, `t` for a tab, and so on.
    ///
    /// SPELLED PER LANGUAGE BECAUSE THE SETS DIFFER AND THE DIFFERENCE IS
    /// SILENT. `\v` is a vertical tab in C, Java, Python and Go and is NOT AN
    /// ESCAPE IN RUST, where `rustc` refuses it; `\U` is Python's and nobody
    /// else's here. A lexer generous enough for all of them would compile a
    /// Rust file `rustc` rejects, which is the same fault as skipping a
    /// character - the file would build here and nowhere else.
    ///
    /// FIVE OF THEM TAKE DIGITS AFTER THE LETTER and are read here rather
    /// than declared separately: `x` two hex digits, `u` four (or `u{...}`
    /// where the language has that form, which is Rust's), `U` eight, and
    /// `0` is the null character with no digits, as every language here
    /// spells it.
    ///
    /// AND A LINE BREAK IS ONE OF THEM. An escapes string containing an
    /// actual newline says that a backslash at the end of a line INSIDE a
    /// literal joins it to the next one and contributes nothing - C and
    /// Python both have that, and Go does not.
    pub escapes: &'a str,
    /// What `'` opens.
    pub quotes: Quotes,
    /// Which comment syntax.
    pub comments: Comments,
    /// How blocks are marked.
    pub layout: Layout,
}

/// The escapes the five original front ends read, and the only ones they did.
///
/// KEPT AS A CONSTANT SO THE OLD ENTRY POINTS CHANGE NOTHING. [`lex`],
/// [`lex_with`], [`lex_all`] and [`lex_located`] all still mean exactly what
/// they meant before [`Dialect`] existed, which is what makes this an
/// addition rather than a rewrite of six parsers' input.
pub const PLAIN_ESCAPES: &str = "ntr\\\"0";

impl<'a> Dialect<'a> {
    /// A brace language with the plain escapes and no character literal:
    /// what every caller of [`lex`] gets.
    pub fn plain(punct: &'a str) -> Self {
        Dialect {
            punct,
            escapes: PLAIN_ESCAPES,
            quotes: Quotes::None,
            comments: Comments::Slashes,
            layout: Layout::Braces,
        }
    }
}

/// Turn source into tokens, accepting only the punctuation named.
///
/// Both C-shaped comment forms are read past, because a program with a
/// comment in it is an ordinary program and refusing one would be a
/// surprising limit.
pub fn lex(src: &str, punct: &str) -> Result<Vec<Token>, String> {
    lex_with(src, punct, Comments::Slashes)
}

/// As [`lex`], with the comment syntax named.
pub fn lex_with(src: &str, punct: &str, comments: Comments) -> Result<Vec<Token>, String> {
    lex_all(src, punct, comments, Layout::Braces)
}

/// As [`lex_with`], with the block layout named too.
///
/// INDENTATION IS WHERE THE SHARED LEXER STOPS BEING SHARED, honestly. Nine
/// of the ten languages here mark a block with a character; Python marks it
/// with the column a line starts in, which needs a count and a stack of the
/// enclosing columns. Everything else - identifiers, literals, punctuation -
/// is still one lexer.
pub fn lex_all(
    src: &str,
    punct: &str,
    comments: Comments,
    layout: Layout,
) -> Result<Vec<Token>, String> {
    lex_located(src, punct, comments, layout).map(|(t, _)| t)
}

/// As [`lex_all`], and the LINE each token was written on beside it.
///
/// ONE LINE PER TOKEN, in a second list rather than inside [`Token`]. A line
/// number is not part of what a token IS - every parser in this tree matches
/// on the token and none of them wants a field it has to ignore in every arm
/// - so the positions ride alongside, indexed by the same cursor the parser
/// already keeps.
///
/// WHY THEY EXIST AT ALL. A `LineNumberTable` is what puts `T.java:2` in a
/// JVM stack trace, and the attribute is four bytes an entry; the SOURCE
/// LINES were the whole of what was missing. A table written without them
/// would be invented, and an invented line number sends a reader to the
/// wrong line with the authority of a real one - worse than no table.
///
/// THE POSITION IS WHERE THE TOKEN'S ITERATION BEGAN, not where it ended, so
/// a word or a number is reported at its first character. A string that runs
/// over a line break is reported at its opening quote, which is what every
/// compiler here does too.
pub fn lex_located(
    src: &str,
    punct: &str,
    comments: Comments,
    layout: Layout,
) -> Result<(Vec<Token>, Vec<u32>), String> {
    lex_dialect(
        src,
        &Dialect {
            punct,
            escapes: PLAIN_ESCAPES,
            quotes: Quotes::None,
            comments,
            layout,
        },
    )
}

/// Read the escape that starts at the backslash `b[j]`.
///
/// Hands back the character it stands for and the index just after it, and
/// `None` for a backslash-newline, which stands for NOTHING - the two lines
/// are one string and the break is not part of it.
///
/// WHICH ESCAPES EXIST IS THE CALLER'S, and this refuses the rest BY NAME.
/// The alternative is what a generous lexer does: read `\v` in Rust as a
/// vertical tab, where `rustc` refuses the program outright, and build a
/// file that builds nowhere else.
fn escape_at(b: &[char], j: usize, escapes: &str) -> Result<(Option<char>, usize), String> {
    let e = *b.get(j + 1).ok_or("a literal ends inside an escape")?;
    // A LINE BREAK AFTER THE BACKSLASH, which is the one escape that is not a
    // character. `\\r\n` is read too, because a file written on Windows has
    // its line breaks spelled that way and the backslash is still the last
    // thing on the line.
    if e == '\n' || (e == '\r' && b.get(j + 2) == Some(&'\n')) {
        if !escapes.contains('\n') {
            return Err("a backslash at the end of a line inside a literal is not \
a continuation in this language, and reading it as one would join two lines \
that the compiler keeps apart"
                .into());
        }
        return Ok((None, if e == '\n' { j + 2 } else { j + 3 }));
    }
    if !escapes.contains(e) {
        return Err(format!(
            "`\\{e}` is not an escape this reads. Guessing at one would put a \
different string in the program than the one on the page"
        ));
    }
    let one = |c: char| Ok((Some(c), j + 2));
    match e {
        'n' => one('\n'),
        't' => one('\t'),
        'r' => one('\r'),
        '0' => one('\0'),
        'a' => one('\u{7}'),
        'b' => one('\u{8}'),
        'f' => one('\u{c}'),
        'v' => one('\u{b}'),
        'e' => one('\u{1b}'),
        'x' | 'u' | 'U' => {
            // HOW MANY HEX DIGITS, and the one form that counts its own.
            // `\u{1F600}` is Rust's and Swift's spelling and takes as many as
            // are inside the braces; `\uXXXX` is Java's, Kotlin's, Python's
            // and ArkTS's and takes exactly four. A lexer that read four of
            // `\u{41}` would consume the closing brace as a digit and refuse
            // a correct program.
            let (start, want) = if e == 'u' && b.get(j + 2) == Some(&'{') {
                (j + 3, 0usize)
            } else {
                (
                    j + 2,
                    match e {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    },
                )
            };
            let mut v = 0u32;
            let mut k = start;
            let mut digits = 0usize;
            while k < b.len() && (want == 0 || digits < want) {
                let Some(h) = b[k].to_digit(16) else { break };
                v = v * 16 + h;
                digits += 1;
                k += 1;
            }
            if digits == 0 || (want != 0 && digits != want) {
                return Err(format!(
                    "`\\{e}` needs {} hex digits after it and has {digits}",
                    if want == 0 {
                        "at least one".to_string()
                    } else {
                        want.to_string()
                    }
                ));
            }
            if want == 0 {
                if b.get(k) != Some(&'}') {
                    return Err("`\\u{` is not closed by `}`".into());
                }
                k += 1;
            }
            // A LONE SURROGATE IS REFUSED RATHER THAN REPLACED. `\uD83D` on its
            // own names half of a character, and the two halves are written as
            // two escapes in Java and ArkTS - so the pair is read here as one
            // character and a half on its own is an error, not U+FFFD.
            if (0xD800..=0xDBFF).contains(&v) {
                let (lo, after) = low_surrogate(b, k)?;
                v = 0x10000 + ((v - 0xD800) << 10) + (lo - 0xDC00);
                k = after;
            }
            let c = char::from_u32(v)
                .ok_or_else(|| format!("`\\{e}` names {v:#x}, which is not a character"))?;
            Ok((Some(c), k))
        }
        // `\\`, `\\"` and `\'` stand for themselves, and so does anything else
        // the language declared: an escape nobody has to translate.
        other => one(other),
    }
}

/// The SECOND HALF of a surrogate pair, at `k`, which has to be there.
fn low_surrogate(b: &[char], k: usize) -> Result<(u32, usize), String> {
    let bad = || {
        "a `\\u` escape names the first half of a character and the second half \
does not follow it. Java and ArkTS write such a character as two escapes, and \
half of one is not a character"
            .to_string()
    };
    if b.get(k) != Some(&'\\') || b.get(k + 1) != Some(&'u') {
        return Err(bad());
    }
    let mut v = 0u32;
    for d in 0..4 {
        let h = b.get(k + 2 + d).and_then(|c| c.to_digit(16)).ok_or_else(bad)?;
        v = v * 16 + h;
    }
    if !(0xDC00..=0xDFFF).contains(&v) {
        return Err(bad());
    }
    Ok((v, k + 6))
}

/// Read a literal that opens at `b[i]` and closes at the next unescaped
/// `close`, resolving its escapes. Hands back the text and the index just
/// after the closing quote.
///
/// ONE READER FOR BOTH QUOTES. A string and a character literal differ in
/// what they MEAN and not in how they are read - both end at an unescaped
/// quote of the kind that opened them, and both resolve the same escapes -
/// so the difference belongs where the token is made and not here.
fn quoted(
    b: &[char],
    i: usize,
    close: char,
    escapes: &str,
    what: &str,
) -> Result<(String, usize), String> {
    let mut s = String::new();
    let mut j = i + 1;
    loop {
        if j >= b.len() {
            return Err(format!("{what} is opened and never closed"));
        }
        if b[j] == close {
            return Ok((s, j + 1));
        }
        if b[j] == '\\' {
            let (ch, next) = escape_at(b, j, escapes)?;
            if let Some(ch) = ch {
                s.push(ch);
            }
            j = next;
            continue;
        }
        s.push(b[j]);
        j += 1;
    }
}

/// As [`lex_located`], for a language that needs more than
/// [`Dialect::plain`] gives it.
pub fn lex_dialect(src: &str, d: &Dialect) -> Result<(Vec<Token>, Vec<u32>), String> {
    let (punct, comments, layout) = (d.punct, d.comments, d.layout);
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();
    // WHERE EACH TOKEN'S ITERATION STARTED, one per token, filled in at the
    // top of the next round. Every arm of the loop below ends in `continue`,
    // so there is no single place after a push to record it - and padding at
    // the top covers however many tokens one round produced, which for a
    // dedent out of three blocks is three.
    let mut spots: Vec<usize> = Vec::new();
    let mut began = 0usize;
    // THE COLUMNS OF THE BLOCKS WE ARE INSIDE, outermost first, and 0 is
    // always at the bottom: a line back at column 0 has left every block.
    let mut columns: Vec<usize> = vec![0];
    let mut at_line_start = layout == Layout::Indentation;
    // HOW DEEP INSIDE BRACKETS WE ARE, because a line break inside a call is
    // not the end of a statement - Python says so too, and a lexer that
    // emitted a newline there would end a statement in the middle of its
    // arguments.
    let mut brackets = 0i32;
    while i < b.len() {
        while spots.len() < out.len() {
            spots.push(began);
        }
        began = i;
        if at_line_start {
            // THE COLUMN THIS LINE STARTS IN. A tab counts as eight, which is
            // what Python's own tokenizer does for a file that mixes them -
            // and mixing them is a thing it warns about rather than a thing
            // this has to solve.
            let mut column = 0usize;
            let mut j = i;
            while j < b.len() && (b[j] == ' ' || b[j] == '\t') {
                column += if b[j] == '\t' { 8 } else { 1 };
                j += 1;
            }
            // A BLANK LINE OR A COMMENT LINE CARRIES NO INDENTATION. Python
            // is explicit about this, and a lexer that took the column of a
            // blank line would close every block the moment somebody left a
            // gap between two statements.
            let blank = j >= b.len()
                || b[j] == '\n'
                || b[j] == '\r'
                || (comments == Comments::Hash && b[j] == '#');
            if blank {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
                if i < b.len() {
                    i += 1;
                }
                continue;
            }
            i = j;
            at_line_start = false;
            let inner = *columns.last().expect("column 0 is always there");
            if column > inner {
                columns.push(column);
                out.push(Token::Indent);
            } else if column < inner {
                while column < *columns.last().expect("column 0 is always there") {
                    columns.pop();
                    out.push(Token::Dedent);
                }
                if column != *columns.last().expect("column 0 is always there") {
                    return Err(format!(
                        "this line starts in column {column}, which matches \
no block it could belong to. Python calls that an unexpected indent, and \
guessing which block it meant would run the line in the wrong one"
                    ));
                }
            }
            continue;
        }
        let c = b[i];
        if c == '\n' {
            if layout == Layout::Indentation && brackets == 0 {
                // ONE NEWLINE PER LOGICAL LINE AND NOT PER BLANK ONE, so a
                // parser that skips them does not have to count.
                if !matches!(out.last(), None | Some(Token::Newline)) {
                    out.push(Token::Newline);
                }
                at_line_start = true;
            }
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if comments == Comments::Hash && c == '#' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if comments == Comments::Slashes && c == '/' && i + 1 < b.len() && b[i + 1] == '/' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if comments == Comments::Slashes && c == '/' && i + 1 < b.len() && b[i + 1] == '*' {
            let mut j = i + 2;
            loop {
                if j + 1 >= b.len() {
                    return Err("a block comment is opened and never closed".into());
                }
                if b[j] == '*' && b[j + 1] == '/' {
                    break;
                }
                j += 1;
            }
            i = j + 2;
            continue;
        }
        if c == '"' {
            let (s, j) = quoted(&b, i, '"', d.escapes, "a string literal")?;
            out.push(Token::Str(s));
            i = j;
            continue;
        }
        // A SINGLE QUOTE OPENS THREE DIFFERENT THINGS, so [`Quotes`] says
        // which - and `Quotes::None` falls through to the punctuation check
        // below, where an undeclared `'` is refused by name. Swift wants
        // exactly that: `'a'` is not Swift and `swiftc` says so.
        if c == '\'' && d.quotes != Quotes::None {
            let what = if d.quotes == Quotes::Str {
                "a string literal"
            } else {
                "a character literal"
            };
            let (s, j) = quoted(&b, i, '\'', d.escapes, what)?;
            i = j;
            if d.quotes == Quotes::Str {
                out.push(Token::Str(s));
                continue;
            }
            let mut it = s.chars();
            let only = it
                .next()
                .ok_or("`''` is a character literal with no character in it")?;
            if it.next().is_some() {
                return Err(format!(
                    "`'{s}'` holds more than one character. A character \
literal holds one, and a string is written with double quotes"
                ));
            }
            out.push(Token::Char(only));
            continue;
        }
        if c.is_ascii_digit() {
            let mut n: i64 = 0;
            while i < b.len() && b[i].is_ascii_digit() {
                n = n * 10 + (b[i] as i64 - '0' as i64);
                if n > i32::MAX as i64 {
                    return Err("an integer literal larger than an `int` holds".into());
                }
                i += 1;
            }
            // A FRACTIONAL PART MAKES IT A DIFFERENT TOKEN, and the DIGIT
            // AFTER THE DOT is what decides rather than the dot itself. Every
            // language here writes a member access with a dot too - `d.toInt()`
            // in Kotlin, `x.len()` in Rust - so a lexer that took `.` as the
            // start of a fraction would read `n.toInt()` as the number `n`
            // followed by an identifier and refuse a correct program.
            //
            // AND `7.` IS NOT READ EITHER, for the same reason from the other
            // side: C accepts it, and none of the seven languages this lexer
            // serves does. One of them - ArkTS - would read `7.` as a member
            // access with a missing name.
            if i + 1 < b.len() && b[i] == '.' && b[i + 1].is_ascii_digit() {
                let mut frac = String::new();
                let mut j = i + 1;
                while j < b.len() && b[j].is_ascii_digit() {
                    frac.push(b[j]);
                    j += 1;
                }
                // AN EXPONENT OR A SUFFIX IS REFUSED BY NAME rather than read
                // past: `1.5e3` read as `1.5` then `e3` is a number followed
                // by an identifier, which parses as something in more than one
                // of these languages and means a thousand times less.
                if j < b.len() && (b[j] == 'e' || b[j] == 'E' || b[j].is_alphabetic()) {
                    return Err(format!(
                        "`{}` follows a floating-point literal. An exponent or a type suffix is not something this reads, and reading the literal without it would put a different number in the program than the one on the page",
                        b[j]
                    ));
                }
                let text = format!("{n}.{frac}");
                let v: f64 = text
                    .parse()
                    .map_err(|_| format!("`{text}` is not a number this reads"))?;
                out.push(Token::Float(v));
                i = j;
                continue;
            }
            out.push(Token::Int(n as i32));
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '$' {
            let mut w = String::new();
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_' || b[i] == '$') {
                w.push(b[i]);
                i += 1;
            }
            out.push(Token::Word(w));
            continue;
        }
        // A TRAILING BACKSLASH JOINS THIS LINE TO THE NEXT ONE, and it is read
        // only where a line break is a token - which here means Python.
        //
        // WHY IT IS NOT READ FOR THE OTHER SIX. A statement ends at `;` or `}`
        // in all of them, so a line break carries nothing and a backslash
        // outside a string is not a continuation but an error - `rustc` and
        // `javac` both refuse one. Splicing it there would accept a program
        // those compilers reject, which is the same fault as skipping a
        // character: the file would compile here and nowhere else.
        //
        // C SPLICES TOO and is not this lexer's business: `cc::lex` has its own
        // reader, trigraphs and all.
        if c == '\\' && layout == Layout::Indentation {
            let mut j = i + 1;
            while j < b.len() && (b[j] == ' ' || b[j] == '\t' || b[j] == '\r') {
                j += 1;
            }
            // THE BACKSLASH HAS TO BE THE LAST THING ON THE LINE, which is
            // Python's own rule and worth enforcing rather than reading past:
            // `n = 3 + \ 4` on one line is a syntax error there, and a lexer
            // that dropped the backslash would compile it.
            if j >= b.len() {
                return Err("a backslash at the end of the file continues a \
line that is not there"
                    .into());
            }
            if b[j] != '\n' {
                return Err(format!(
                    "`\\` continues a line and has to be the last character \
on it; `{}` follows it. Python refuses that too",
                    b[j]
                ));
            }
            // AND `at_line_start` IS LEFT ALONE, which is the whole of what
            // makes this a continuation: the next line's indentation is then
            // ordinary whitespace inside a statement rather than a column to
            // compare against the block stack. Setting it would open or close
            // a block in the middle of an expression.
            i = j + 1;
            continue;
        }
        if punct.contains(c) {
            if c == '(' || c == '[' {
                brackets += 1;
            }
            if c == ')' || c == ']' {
                brackets -= 1;
            }
            out.push(Token::Punct(c));
            i += 1;
            continue;
        }
        return Err(format!("`{c}` is not a character this reads"));
    }
    if layout == Layout::Indentation {
        // THE LAST LINE ENDS AND EVERY BLOCK CLOSES, whether or not the file
        // ends with a line break. A parser that had to treat the end of the
        // tokens as an implicit dedent would be re-deriving this.
        if !matches!(out.last(), None | Some(Token::Newline)) {
            out.push(Token::Newline);
        }
        while columns.len() > 1 {
            columns.pop();
            out.push(Token::Dedent);
        }
    }
    while spots.len() < out.len() {
        spots.push(began);
    }
    // THE CHARACTER INDEX TURNED INTO A LINE, counted once over the file
    // rather than tracked through the loop. Four places above read past a
    // line break - a comment, a blank line, a continuation and the ordinary
    // newline - and a counter bumped at each of them is four chances to miss
    // one. A scan cannot miss one.
    let mut line_at: Vec<u32> = Vec::with_capacity(b.len() + 1);
    let mut line = 1u32;
    for c in &b {
        line_at.push(line);
        if *c == '\n' {
            line += 1;
        }
    }
    line_at.push(line);
    let lines = spots
        .iter()
        .map(|s| *line_at.get(*s).unwrap_or(&line))
        .collect();
    Ok((out, lines))
}

/// Name a token for an error message.
pub fn describe(t: Option<&Token>) -> String {
    match t {
        None => "the end of the program".into(),
        Some(Token::Word(w)) => format!("`{w}`"),
        Some(Token::Str(s)) => format!("the string {s:?}"),
        Some(Token::Char(c)) => format!("`'{c}'`"),
        Some(Token::Int(v)) => format!("`{v}`"),
        Some(Token::Float(v)) => format!("`{v}`"),
        Some(Token::Punct(c)) => format!("`{c}`"),
        Some(Token::Newline) => "the end of the line".into(),
        Some(Token::Indent) => "an indented block".into(),
        Some(Token::Dedent) => "the end of a block".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_only_gets_the_punctuation_it_declared() {
        // `!` is Rust's and not Java's, and a lexer shared without this
        // would quietly accept it for both.
        assert!(lex("a!", "!").is_ok());
        let e = lex("a!", "{}").expect_err("not declared");
        assert!(e.contains("not a character this reads"), "{e}");
    }

    #[test]
    fn a_string_escape_is_resolved_rather_than_passed_through() {
        assert_eq!(lex("\"a\\nb\"", "").expect("lexes"), vec![Token::Str("a\nb".into())]);
        let e = lex("\"\\q\"", "").expect_err("not an escape");
        assert!(e.contains("not an escape this reads"), "{e}");
    }

    #[test]
    fn an_unterminated_literal_or_comment_is_refused() {
        assert!(lex("\"open", "").expect_err("no quote").contains("never closed"));
        assert!(lex("/* open", "").expect_err("no close").contains("never closed"));
    }

    /// THE TWO SYNTAXES CONFLICT AND THAT IS WHY IT IS A PARAMETER. The
    /// same four characters are a comment in one language and an operator in
    /// the other, and getting it wrong is silent: `7 // 5` becomes `7`.
    #[test]
    fn python_divides_where_the_others_comment() {
        assert_eq!(
            lex_with("7 // 5", "/", Comments::Hash).expect("lexes"),
            vec![
                Token::Int(7),
                Token::Punct('/'),
                Token::Punct('/'),
                Token::Int(5)
            ]
        );
        assert_eq!(
            lex_with("7 // 5", "/", Comments::Slashes).expect("lexes"),
            vec![Token::Int(7)]
        );
        assert_eq!(
            lex_with("# a\nx", "", Comments::Hash).expect("lexes"),
            vec![Token::Word("x".into())]
        );
        // And `#` is not a comment for the others, where it is Rust's
        // attribute sigil and must be refused rather than skipped.
        let e = lex_with("# a", "", Comments::Slashes).expect_err("not declared");
        assert!(e.contains("not a character this reads"), "{e}");
    }

    /// A TRAILING BACKSLASH CONTINUES A LINE WHERE THE LINE BREAK IS A TOKEN,
    /// and is an error where it is not. One rule, two answers, and the
    /// parameter is what tells them apart - the same shape [`Comments`] has.
    #[test]
    fn a_backslash_continues_a_line_in_python_and_is_refused_elsewhere() {
        // `n = 3 + \` then `4` is ONE logical line, so there is one newline at
        // the end of it and not two.
        let t = lex_all(
            "n = 3 + \\\n    4\nprint(n)\n",
            "()+-*/=,",
            Comments::Hash,
            Layout::Indentation,
        )
        .expect("the continuation joins the lines");
        assert_eq!(
            t.iter().filter(|x| **x == Token::Newline).count(),
            2,
            "one newline per logical line, and there are two: {t:?}"
        );
        // AND NO INDENT, which is the part that would be silent: the second
        // line starts in column 4, and a lexer that counted it would open a
        // block in the middle of an expression.
        assert!(
            !t.contains(&Token::Indent) && !t.contains(&Token::Dedent),
            "the continued line opened a block: {t:?}"
        );

        // THE BACKSLASH HAS TO END THE LINE.
        let e = lex_all("n = 3 + \\ 4\n", "()+-*/=", Comments::Hash, Layout::Indentation)
            .expect_err("something follows it");
        assert!(e.contains("last character"), "{e}");

        // AND IN A BRACE LANGUAGE IT IS STILL NOT A CHARACTER THIS READS,
        // because a line break carries nothing there and `rustc` refuses one
        // too. Accepting it would compile a file no other compiler takes.
        let e = lex("let n = 3 + \\\n 4;", "=+;").expect_err("not Python");
        assert!(e.contains("not a character this reads"), "{e}");
    }

    #[test]
    fn comments_are_read_past() {
        assert_eq!(
            lex("// a\nx /* b */ y", "").expect("lexes"),
            vec![Token::Word("x".into()), Token::Word("y".into())]
        );
    }

    #[test]
    fn an_integer_too_large_for_an_int_is_refused_rather_than_wrapped() {
        let e = lex("99999999999", "").expect_err("too large");
        assert!(e.contains("larger than an `int`"), "{e}");
    }
}
