//! The C++ compiler.
//!
//! IT LOWERS TO THE C COMPILER'S TREE RATHER THAN HAVING A BACK END OF ITS
//! OWN. [`crate::cc::x86`] is three thousand lines of System V: the eightbyte
//! classification that decides how a struct is passed, a register save area
//! for varargs, GOT-aware addressing, a stack kept 16-byte aligned at every
//! call. That code builds libuv and its archive passes libuv's own test suite
//! at the same numbers gcc gets. Writing a second one would be the worst
//! trade available here.
//!
//! So this is a FRONT END. It produces a [`crate::cc::ast::Unit`] - the same
//! typed tree the C parser produces - and hands it to the same code generator.
//! `cc/mod.rs` says an intermediate form earns its keep once there are
//! several front ends to lower from; this is that second front end, and the C
//! tree is that form.
//!
//! WHAT THAT COSTS, AND WHY IT IS STILL RIGHT. The C tree cannot say
//! `const`, cannot say `T&`, and has no notion of a class. None of those
//! survive to code generation in any compiler:
//!
//!   - `const` decides overload resolution and the mangled name, and then it
//!     is gone. It lives in this module's own type system and nowhere else.
//!   - a reference IS a pointer once the front end has decided where the
//!     automatic dereferences go.
//!   - a member function IS a free function whose first parameter is `this`,
//!     and a virtual call IS a load from a table and an indirect call -
//!     machinery `cc::x86::call` already has, including the fix it records for
//!     an indirect callee being clobbered by its own arguments.
//!
//! The pipeline:
//!
//!   cc::lex    text        -> tokens, in the C++ dialect
//!   cc::pp     tokens      -> tokens, with directives executed
//!   parse      tokens      -> a typed C++ tree, with classes and templates
//!   mangle     a decl      -> its Itanium ABI symbol name
//!   lower      C++ tree    -> a cc::ast::Unit
//!   cc::x86    that unit   -> x86-64 System V assembly
//!
//! THE ITANIUM ABI IS MATCHED RATHER THAN INVENTED. A C++ compiler whose
//! `std::string` is not the system one cannot include `<string>`, and a
//! compiler that cannot include `<string>` compiles a C++-shaped language
//! rather than C++. So the mangling is the real one, the vtable layout is the
//! real one, and the output links against the real libstdc++.

/// WHAT THIS FRONT END DOES NOT IMPLEMENT, DECLARED WHERE A TEST CAN READ IT.
///
/// Twenty-two places in this front end refuse a program by name, and before this
/// table three of them had a test - all three about exceptions. The rest
/// existed as a message nobody exercised, which is the state the C front end
/// was in too: a refusal is only a safeguard while something checks that it
/// still fires and still says which feature.
///
/// `driver.rs` already had the mechanism. `refused_because` asserts a program
/// is refused AND that the reason contains a given string, which is exactly
/// what these need - a refusal that stops naming its feature is as bad as one
/// that stops firing, because the reader is then told their correct program is
/// wrong.
///
/// THE TRIGGER IS PART OF THE DECLARATION, and writing them down found two
/// things no reading of the code would have. [`Trigger`] says what it costs to
/// reach each refusal, and two of them cannot be reached at all.
pub struct Unimplemented {
    /// A short name for the feature.
    pub feature: &'static str,
    /// Enough of what the refusal prints to find it in the source.
    pub says: &'static str,
    /// What it takes to reach it.
    pub trigger: Trigger,
}

/// How a refusal can be reached, which is not the same for all of them.
pub enum Trigger {
    /// Ordinary C++ reaches it, and this test proves it.
    Reachable { case: &'static str },
    /// ONLY A MALFORMED PROGRAM REACHES IT, which makes the message dead for
    /// the syntax anybody writes. A declared defect, not a quirk: `defect`
    /// says what a correct program is told instead.
    OnlyMalformed { case: &'static str, defect: &'static str },
    /// A defensive arm nothing can reach, because an earlier stage refuses
    /// first. Left in place and declared rather than deleted - the day the
    /// earlier stage learns the syntax, this is what catches it.
    Unreachable { blocked_by: &'static str },
}

/// Every feature this front end refuses by name. Each trigger was run against
/// the built compiler before it was written down.
pub const UNIMPLEMENTED: &[Unimplemented] = &[
    Unimplemented {
        feature: "an attribute that changes the type",
        says: "changes the type and is not implemented",
        trigger: Trigger::Reachable { case: "an_attribute_that_changes_a_type_is_refused" },
    },
    Unimplemented {
        feature: "an explicit specialisation of a function",
        says: "an explicit specialisation of a function is not implemented",
        trigger: Trigger::Reachable { case: "an_explicit_specialisation_is_refused" },
    },
    Unimplemented {
        feature: "`using Base::member;` in a class",
        says: "in a class is not implemented: it un-hides the",
        trigger: Trigger::Reachable { case: "a_using_declaration_in_a_class_is_refused" },
    },
    Unimplemented {
        feature: "a class defined inside a function",
        says: "a class defined inside a function is not implemented",
        trigger: Trigger::Reachable { case: "a_class_inside_a_function_is_refused" },
    },
    Unimplemented {
        feature: "a range `for` over anything but an array",
        says: "is not implemented: only an array of known length",
        trigger: Trigger::Reachable { case: "a_range_for_over_a_non_array_is_refused" },
    },
    // MULTIPLE INHERITANCE IS NO LONGER ONE OF THESE. It was one entry
    // covering every shape of it; what is left is two narrow refusals about
    // the ABI's vtable rules, and both name the one thing the program can
    // change to get past them.
    Unimplemented {
        feature: "a polymorphic base that is not the first one written",
        says: "has virtual functions and is not the first base, which is not implemented",
        trigger: Trigger::Reachable { case: "a_polymorphic_base_written_second_is_refused" },
    },
    Unimplemented {
        feature: "one override of virtual functions in two different bases",
        says: "overrides a virtual function in more than one base, which is not implemented",
        trigger: Trigger::Reachable { case: "an_override_in_two_bases_is_refused" },
    },
    Unimplemented {
        feature: "a pack expansion in a lambda's capture list",
        says: "a pack expansion in a lambda capture list is not implemented",
        trigger: Trigger::Reachable { case: "a_capture_pack_is_refused" },
    },
    Unimplemented {
        feature: "an init-capture",
        says: "an init-capture `[name = expr]` is not implemented",
        trigger: Trigger::Reachable { case: "an_init_capture_is_refused" },
    },
    Unimplemented {
        feature: "a lambda that captures `this`",
        says: "a capture of `this` is not implemented",
        trigger: Trigger::Reachable { case: "a_this_capture_is_refused" },
    },
    Unimplemented {
        feature: "a lambda that names a member of the enclosing class",
        says: "that is not implemented, for the reason a",
        trigger: Trigger::Reachable { case: "a_lambda_naming_a_member_is_refused" },
    },
    Unimplemented {
        feature: "capturing an array by copy",
        says: "by copy is not implemented: an array member",
        trigger: Trigger::Reachable { case: "an_array_captured_by_copy_is_refused" },
    },
    Unimplemented {
        feature: "a lambda that returns another lambda",
        says: "a lambda that returns another lambda is not implemented",
        trigger: Trigger::Reachable { case: "a_lambda_returning_a_lambda_is_refused" },
    },
    Unimplemented {
        feature: "choosing between a partial specialisation and the primary template",
        says: "one and the primary template is not implemented",
        trigger: Trigger::Reachable { case: "a_partial_specialisation_is_refused" },
    },
    Unimplemented {
        feature: "a pointer to a member function",
        says: "a pointer to a member function is not implemented",
        trigger: Trigger::Reachable { case: "a_pointer_to_a_member_function_is_refused" },
    },
    Unimplemented {
        feature: "va_arg",
        says: "`va_arg` is not implemented: its second argument is a TYPE",
        trigger: Trigger::Reachable { case: "va_arg_is_refused" },
    },
    Unimplemented {
        feature: "a placement `new T[n]`",
        says: "a placement `new T[n]` is not implemented",
        trigger: Trigger::Reachable { case: "a_placement_new_array_is_refused" },
    },
    Unimplemented {
        feature: "`new T[n]` where T has a constructor",
        says: "where T has a constructor is not implemented",
        trigger: Trigger::Reachable { case: "a_new_array_with_a_constructor_is_refused" },
    },
    Unimplemented {
        feature: "a conversion operator",
        says: "a conversion operator is not implemented",
        trigger: Trigger::OnlyMalformed {
            case: "a_conversion_operator_is_refused_only_when_malformed",
            defect: "A WELL-FORMED CONVERSION OPERATOR NEVER REACHES THIS MESSAGE. \
`operator int();` has no return type, which is what makes it a conversion operator, and \
the member parser demands a declaration specifier before a declarator - so the reader of \
`struct A { operator int(); };` is told `expected a type, found `operator``, which blames \
a correct program. Only `int operator int();`, which is not C++ at all, reaches the \
refusal that was written for this feature. Recorded here rather than left as a surprise; \
the fix is in the member list and is not taken in the change that found it",
        },
    },
    Unimplemented {
        feature: "a brace too short for an aggregate with a class member",
        says: "to be value-initialised, which is not implemented for the",
        trigger: Trigger::Reachable {
            case: "a_short_brace_with_a_class_member_is_refused",
        },
    },
    Unimplemented {
        feature: "a unary operator with no rule",
        says: "`{op}` is not implemented",
        trigger: Trigger::Unreachable {
            blocked_by: "the parser, which refuses an operator it does not know before any \
lowering runs. `-`, `~`, `!` and `+` are handled and `*` and `&` are handled elsewhere, so \
nothing a program can write arrives here",
        },
    },
    Unimplemented {
        feature: "a binary operator with no rule",
        says: "`{other}` is not implemented",
        trigger: Trigger::Unreachable {
            blocked_by: "the parser, for the same reason. `x <=> y` - the obvious candidate - \
is refused as `expected `)`, found `<=>`` long before the lowering sees an operator at all",
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The stages a refusal can come from. `driver.rs` IS DELIBERATELY NOT
    /// HERE, and leaving it in cost one failing run: the cases below quote the
    /// refusals they expect, so counting their own expectations as refusals put
    /// the total at 25 against a register of 14. A test that counts itself
    /// measures itself.
    const SOURCES: &[&str] = &[
        include_str!("parse.rs"),
        include_str!("exprs.rs"),
        include_str!("lower.rs"),
        include_str!("body.rs"),
        include_str!("ty.rs"),
        include_str!("mangle.rs"),
        include_str!("publish.rs"),
    ];

    #[test]
    fn every_declared_gap_is_in_the_source_and_carries_a_trigger() {
        let driver = include_str!("driver.rs");
        for u in UNIMPLEMENTED {
            assert!(
                SOURCES.iter().any(|src| src.contains(u.says)),
                "the register says `{}` prints {:?} and no source here does",
                u.feature,
                u.says
            );
            match &u.trigger {
                Trigger::Reachable { case } | Trigger::OnlyMalformed { case, .. } => {
                    assert!(
                        driver.contains(&format!("fn {case}(")),
                        "`{}` is declared with case `{case}`, which driver.rs does not define",
                        u.feature
                    );
                }
                Trigger::Unreachable { blocked_by } => {
                    assert!(
                        !blocked_by.is_empty(),
                        "`{}` is declared unreachable with no reason",
                        u.feature
                    );
                }
            }
        }
    }

    #[test]
    fn every_refusal_in_the_source_is_declared() {
        // The same arithmetic the C front end uses: every `is not implemented`
        // in this front end's own code has to be attributable to an entry, so
        // a refusal added tomorrow raises the total, matches nothing and fails
        // here until it is declared and given a trigger.
        let code: String = SOURCES
            .iter()
            .flat_map(|src| src.lines())
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<&str>>()
            .join("\n");

        let found = code.matches("is not implemented").count();
        let declared: usize = UNIMPLEMENTED
            .iter()
            .map(|u| code.matches(u.says).count())
            .sum();
        assert_eq!(
            found, declared,
            "this front end refuses {found} things by name and the register accounts for \
             {declared}. Every refusal needs an entry in `UNIMPLEMENTED` and a case in \
             driver.rs, or it can be dropped silently"
        );
    }
}

pub mod ast;
pub mod body;
pub mod exprs;
pub mod driver;
pub mod lower;
pub mod mangle;
pub mod parse;
pub mod publish;
pub mod ty;
