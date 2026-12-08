# EVERY PRODUCTION OF TEN LANGUAGES, TAKEN FROM THE LANGUAGE'S OWN GRAMMAR.
#
# WHY THIS EXISTS. src/dictionary.rs was first written on 2026-12-08 from
# recollection: 124 constructs somebody thought of, with a sample each. The
# numerator was honest - every sample really ran through the front end - and
# the denominator was invented, so "2 of 12" said nothing about Rust. Two of
# the samples turned out to be wrong about the LANGUAGE rather than about this
# compiler, which is what working from memory looks like when it fails.
#
# So the denominator comes from the documents now, and this script is what
# puts it there. It reads each language's published grammar and emits
# src/grammars.rs: one entry per production, spelled as the document spells
# it, with the document named beside the count so anybody can check it.
#
#   python -I tools/grammars.py <dir-of-downloaded-grammars> --emit src/grammars.rs
#
# WHERE THE DOCUMENTS COME FROM. Nine are fetched and one is already on this
# machine. The script does not download: a grammar is a dependency and this
# tree does not fetch its dependencies behind the engineer's back.
#
#   c       https://port70.net/~nsz/c/c11/n1570.html            -> c.html
#           ISO/IEC 9899 N1570, the C standard; the grammar is collected in
#           Annex A and printed again in the clause that defines each piece.
#   c++     https://eel.is/c++draft/gram                        -> cxx.html
#           the working draft's own grammar summary.
#   c#      https://raw.githubusercontent.com/dotnet/csharpstandard/draft-v8/standard/grammar.md
#                                                               -> cs.md
#           ECMA-334's grammar annex, in the standard's own repository.
#   rust    https://doc.rust-lang.org/reference/grammar.html     -> rust.html
#           the Rust Reference's grammar summary.
#   swift   https://codeload.github.com/swiftlang/swift-book/tar.gz/refs/heads/main
#                                                               -> swiftbook/
#           The Swift Programming Language. The grammar is not one file: each
#           reference-manual chapter carries its own productions and the book
#           has a bin/generate-grammar that collects them, so all nine
#           chapters are read.
#   go      C:/Development/toolchains/go/doc/go_spec.html        -> go_spec.html
#           ALREADY ON THIS MACHINE. The Go specification ships in the
#           toolchain, which is the only one of the ten that does.
#   java    https://docs.oracle.com/javase/specs/jls/se21/html/jls-19.html
#                                                               -> java.html
#           the JLS's chapter 19, which is the collected syntax.
#   kotlin  https://raw.githubusercontent.com/Kotlin/kotlin-spec/master/grammar/src/main/antlr/KotlinParser.g4
#           https://raw.githubusercontent.com/Kotlin/kotlin-spec/master/grammar/src/main/antlr/KotlinLexer.g4
#           the Kotlin specification's own ANTLR grammar, parser and lexer.
#   python  https://raw.githubusercontent.com/python/cpython/main/Grammar/python.gram
#           CPython's PEG grammar - the file the parser is generated FROM,
#           which is as close to the language as a grammar gets.
#   arkts   https://raw.githubusercontent.com/harmony-contrib/tree-sitter-arkts/master/common/define-grammar.js
#                                                               -> arkts.js
#           https://raw.githubusercontent.com/tree-sitter/tree-sitter-javascript/v0.23.1/grammar.js
#                                                               -> javascript.js
#           ArkTS's own grammar, and the JavaScript base it extends, pinned
#           at the version tree-sitter-arkts asks for. IT IS A COMMUNITY
#           GRAMMAR AND NOT HUAWEI'S - no official one is published - and the
#           row and the `source` string both say so. The first attempt here
#           used TypeScript's specification instead, archived at 1.8, which
#           predates ES modules and decorators and therefore had no
#           production for the @Entry and @State every ArkUI page is built
#           from; three samples had to name no production at all. This
#           grammar has arkui_dsl_decorator, struct_declaration and
#           import_statement, so all three now name one.

import glob
import html
import io
import json
import os
import re
import sys

NL = chr(10)


def text(path, strip_tags=False):
    s = io.open(path, encoding='utf-8', errors='replace').read()
    if strip_tags:
        s = re.sub(r'<[^>]+>', '', s)
    return s


def uniq(names):
    out = []
    for n in names:
        if n and n not in out:
            out.append(n)
    return out


def go(d):
    import html as H
    s = text(os.path.join(d, 'go_spec.html'))
    names = []
    for b in re.findall(r'<pre class="ebnf">(.*?)</pre>', s, re.S):
        b = H.unescape(re.sub(r'<[^>]+>', '', b))
        for line in b.split(NL):
            m = re.match(r'^([A-Za-z_][A-Za-z0-9_]*)\s*=', line)
            if m:
                names.append(m.group(1))
    return names, 'the Go specification, which ships in the toolchain at \
doc/go_spec.html - every production of its 62 ebnf blocks'


def c(d):
    import html as H
    s = H.unescape(text(os.path.join(d, 'c.html'), strip_tags=True)).replace(chr(13), '')
    # N1570 prints every production twice - in the clause that defines it and
    # again in Annex A - and both carry the defining clause in front:
    # ` (6.9) translation-unit:`. The whole document is scanned and the names
    # deduped, which gives Annex A's set without having to find the annex.
    names = re.findall(r'^[ \t]*\([0-9A-Z.]+\)[ \t]*([a-zA-Z][a-zA-Z0-9-]*):[ \t]*$', s, re.M)
    return names, 'ISO/IEC 9899 N1570 - the C standard - whose grammar is \
collected in Annex A'


def cxx(d):
    s = text(os.path.join(d, 'cxx.html'))
    names = re.findall(r"<span id='nt:([a-zA-Z][a-zA-Z0-9-]*)'>", s)
    return names, "the C++ working draft's own grammar summary, eel.is/c++draft/gram"


def cs(d):
    s = text(os.path.join(d, 'cs.md'))
    names = re.findall(r'^([a-zA-Z_][a-zA-Z0-9_]*)\s*$', s, re.M)
    names += re.findall(r'^([A-Z_][A-Z0-9_]*)\s*:', s, re.M)
    names += re.findall(r'^([a-z_][a-zA-Z0-9_]*)\s*:', s, re.M)
    return names, "ECMA-334's grammar annex, from the C# standard's own repository"


def rust(d):
    s = text(os.path.join(d, 'rust.html'))
    names = re.findall(r'id="railroad-summary-([A-Za-z_][A-Za-z0-9_]*)"', s)
    return names, "the Rust Reference's grammar summary"


def swift(d):
    names = []
    for p in sorted(glob.glob(os.path.join(d, 'swiftbook', '*', 'TSPL.docc', 'ReferenceManual', '*.md'))):
        names += re.findall(r'^>\s*\*([a-z][a-z0-9-]*)\*\s*→', text(p), re.M)
    return names, 'The Swift Programming Language, reference manual - the \
productions of all nine chapters, which is what the book\'s own \
bin/generate-grammar collects'


def java(d):
    s = text(os.path.join(d, 'java.html'))
    names = re.findall(r'class="lhs">([A-Za-z][A-Za-z0-9]*):</div>', s)
    return names, 'the Java Language Specification SE 21, chapter 19 - the \
collected syntax'


def kotlin(d):
    names = []
    for f in ('kotlin_parser.g4', 'kotlin_lexer.g4'):
        s = re.sub(r'/\*.*?\*/', '', text(os.path.join(d, f)), flags=re.S)
        names += re.findall(r'^([a-zA-Z_][a-zA-Z0-9_]*)\s*$', s, re.M)
        names += re.findall(r'^([a-zA-Z_][a-zA-Z0-9_]*)\s*:', s, re.M)
    drop = {'grammar', 'options', 'tokens', 'import', 'fragment', 'channels'}
    return [n for n in names if n not in drop], "the Kotlin specification's \
own ANTLR grammar, KotlinParser.g4 and KotlinLexer.g4"


def python_(d):
    s = re.sub(r'^\s*#.*$', '', text(os.path.join(d, 'python.gram')), flags=re.M)
    names = re.findall(r'^([a-z_][a-zA-Z0-9_]*)(?:\[[^\]]*\])?\s*(?:\(memo\)\s*)?:', s, re.M)
    return names, "CPython's own PEG grammar - the file its parser is \
generated from"


def arkts(d):
    # ArkTS DOES have a published grammar, and finding it is the reason this
    # row stopped being a substitute: harmony-contrib/tree-sitter-arkts, whose
    # `common/define-grammar.js` extends tree-sitter-javascript. Both halves
    # are counted, because the ArkTS file overrides and adds to the base
    # rather than restating it - and the base is pinned at the version its
    # own package.json asks for, tree-sitter-javascript 0.23.1, so the
    # denominator cannot drift under us.
    rule = re.compile(r'^    ([A-Za-z_][A-Za-z0-9_]*):\s*(?:\$|_)\s*=>')

    def rules(name):
        t = text(os.path.join(d, name))
        at = t.find(chr(10) + '  rules: {')
        if at < 0:
            raise SystemExit(name + ': no rules block, the grammar moved')
        out = []
        for line in t[at:].split(chr(10)):
            m = rule.match(line)
            if m and m.group(1) not in out:
                out.append(m.group(1))
        return out

    names = rules('javascript.js')
    for n in rules('arkts.js'):
        if n not in names:
            names.append(n)
    return names, "the ArkTS grammar of harmony-contrib/tree-sitter-arkts, common/define-grammar.js, over the tree-sitter-javascript 0.23.1 base it extends - a community grammar and not Huawei's, which is said out loud because no official one is published, but a machine-readable one that names the struct, the ArkUI DSL and the decorators @Entry and @State are"


# The order the register's section 1 names them in.
TEN = [
    ('c', c), ('c++', cxx), ('c#', cs), ('rust', rust), ('swift', swift),
    ('go', go), ('java', java), ('kotlin', kotlin), ('arkts', arkts),
    ('python', python_),
]

FRONT_END = {
    'c': 'crate::cc - pp, lex, parse',
    'c++': 'crate::cxx - parse, body, exprs, lower, mangle',
    'c#': 'crate::cs - lex, parse, bind, cil',
    'rust': 'crate::rustfe over crate::tokens',
    'swift': 'crate::swift over crate::tokens',
    'go': 'crate::go over crate::tokens',
    'java': 'crate::java over crate::tokens',
    'kotlin': 'crate::kotlin over crate::tokens',
    'arkts': 'crate::arkts over crate::tokens',
    'python': 'crate::python over crate::tokens, with INDENT and DEDENT',
}

HEAD = '''//! EVERY PRODUCTION OF THE TEN LANGUAGES, FROM THE LANGUAGE'S OWN GRAMMAR.
//!
//! GENERATED BY `tools/grammars.py` AND NOT EDITED BY HAND. That script names
//! the document each list comes from, and [`Grammar::source`] carries the
//! name into the binary, so `librarian dictionary` prints a denominator a
//! reader can check against the standard rather than one they have to trust.
//!
//! WHY IT IS GENERATED. [`crate::dictionary`] was written from recollection
//! first: 124 constructs somebody thought of. The numerator was honest and
//! the denominator was invented, so "2 of 12" said nothing about Rust - and
//! two of those 124 samples were wrong about the LANGUAGE rather than about
//! this compiler, which is what memory looks like when it fails. A grammar
//! cannot be argued with.
//!
//! WHAT A PRODUCTION IS HERE: a nonterminal the document defines, spelled as
//! the document spells it - `function-definition` in C, `FunctionDecl` in Go,
//! `function_def` in Python. Lexical productions are in: `hex_digit` is part
//! of Go and a front end that cannot read one cannot read Go.
//!
//! AND THE COUNT IS A FLOOR, NOT A TARGET. Reading every production of a
//! language is not implementing the language - [`crate::dictionary`] says so
//! at length - and nine of these ten lists come from a current document while
//! ArkTS's comes from a substitute, which its own row says out loud.

/// One language's grammar, as its own document publishes it.
pub struct Grammar {
    /// The language, spelled as every register in this tree spells it.
    pub language: &'static str,
    /// The module that reads it.
    pub front_end: &'static str,
    /// WHICH DOCUMENT, so the number below can be checked against it.
    pub source: &'static str,
    /// Every production of that document, in the order it defines them.
    pub productions: &'static [&'static str],
}

impl Grammar {
    /// How many productions the language has, by its own document's count.
    pub fn len(&self) -> usize {
        self.productions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.productions.is_empty()
    }

    pub fn has(&self, production: &str) -> bool {
        self.productions.iter().any(|p| *p == production)
    }
}

/// The ten.
pub const GRAMMARS: &[Grammar] = &[
'''

TAIL = '''];

/// One language's grammar, by the name every register in this tree uses.
pub fn of(language: &str) -> Option<&'static Grammar> {
    GRAMMARS.iter().find(|g| g.language == language)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ten, and only the ten, spelled as the lexer's own list spells them.
    #[test]
    fn a_grammar_for_each_of_the_ten_languages() {
        assert_eq!(GRAMMARS.len(), 10, "ten languages, ten grammars");
        for l in crate::lexer::STAGES[0].languages {
            assert!(of(l).is_some(), "{l} is lexed by this tree and has no grammar");
        }
    }

    /// A LIST WITH NO DOCUMENT BEHIND IT IS THE DEFECT THIS FILE REPLACED.
    #[test]
    fn every_grammar_names_the_document_it_came_from() {
        for g in GRAMMARS {
            assert!(!g.source.is_empty(), "{} names no source document", g.language);
            assert!(
                g.len() > 100,
                "{} has only {} productions, which is too few for a published \\
grammar and means the extractor's pattern stopped matching the document",
                g.language,
                g.len()
            );
            let mut seen: Vec<&str> = Vec::new();
            for p in g.productions {
                assert!(!p.is_empty(), "{}: an empty production name", g.language);
                assert!(!seen.contains(p), "{}: `{p}` is listed twice", g.language);
                seen.push(p);
            }
        }
    }
}
'''


def emit(out, data):
    body = []
    for name, _ in TEN:
        d = data[name]
        body.append('    Grammar {')
        body.append('        language: "%s",' % name)
        body.append('        front_end: "%s",' % FRONT_END[name])
        src = d['source'].replace('"', "'")
        line = '        source: "'
        chunks = []
        cur = ''
        for w in src.split(' '):
            if len(cur) + len(w) + 1 > 70:
                chunks.append(cur)
                cur = w
            else:
                cur = (cur + ' ' + w).strip()
        chunks.append(cur)
        if len(chunks) == 1:
            body.append(line + chunks[0] + '",')
        else:
            body.append(line + chunks[0] + ' \\')
            for ch in chunks[1:-1]:
                body.append(ch + ' \\')
            body.append(chunks[-1] + '",')
        body.append('        productions: &[')
        row = '           '
        for p in d['productions']:
            item = ' "%s",' % p
            if len(row) + len(item) > 94:
                body.append(row)
                row = '           '
            row += item
        if row.strip():
            body.append(row)
        body.append('        ],')
        body.append('    },')
    io.open(out, 'w', encoding='utf-8', newline=NL).write(HEAD + NL.join(body) + NL + TAIL)
    print('wrote %s' % out)


def main():
    d = sys.argv[1]
    data = {}
    for name, fn in TEN:
        names, source = fn(d)
        u = uniq(names)
        data[name] = {'source': source, 'productions': u}
        print('%-7s %4d productions (%d raw)' % (name, len(u), len(names)))
    print('%d productions over ten languages' % sum(len(v['productions']) for v in data.values()))
    if '--emit' in sys.argv:
        emit(sys.argv[sys.argv.index('--emit') + 1], data)
    if '--json' in sys.argv:
        out = sys.argv[sys.argv.index('--json') + 1]
        io.open(out, 'w', encoding='utf-8').write(json.dumps(data, indent=1))
        print('wrote %s' % out)
    if '--check' in sys.argv:
        # A sample's production must be one the document defines. Guessing a
        # plausible name is exactly the failure this file exists to stop.
        want = json.load(io.open(sys.argv[sys.argv.index('--check') + 1], encoding='utf-8'))
        bad = 0
        for lang, rows in want.items():
            names = data[lang]['productions']
            for feature, prod in rows:
                if prod and prod not in names:
                    near = difflib.get_close_matches(prod, names, n=4, cutoff=0.4)
                    print('%-7s %-42s MISS  %s' % (lang, prod, ', '.join(near)))
                    bad += 1
        print('%d sample names are not in their grammar' % bad)
        return 1 if bad else 0
    return 0


if __name__ == '__main__':
    sys.exit(main())
