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
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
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
        if punct.contains(c) {
            out.push(Token::Punct(c));
            i += 1;
            continue;
        }
        return Err(format!("`{c}` is not a character this reads"));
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
