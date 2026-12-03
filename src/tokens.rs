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
    /// An integer literal.
    Int(i32),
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
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();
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
            let mut s = String::new();
            let mut j = i + 1;
            loop {
                if j >= b.len() {
                    return Err("a string literal is opened and never closed".into());
                }
                match b[j] {
                    '"' => break,
                    '\\' => {
                        j += 1;
                        let e = *b.get(j).ok_or("a string ends inside an escape")?;
                        s.push(match e {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            '\\' => '\\',
                            '"' => '"',
                            '0' => '\0',
                            other => {
                                return Err(format!(
                                    "`\\{other}` is not an escape this reads. \
Guessing at one would put a different string in the program than the one on \
the page"
                                ))
                            }
                        });
                    }
                    other => s.push(other),
                }
                j += 1;
            }
            out.push(Token::Str(s));
            i = j + 1;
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
    Ok(out)
}

/// Name a token for an error message.
pub fn describe(t: Option<&Token>) -> String {
    match t {
        None => "the end of the program".into(),
        Some(Token::Word(w)) => format!("`{w}`"),
        Some(Token::Str(s)) => format!("the string {s:?}"),
        Some(Token::Int(v)) => format!("`{v}`"),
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
