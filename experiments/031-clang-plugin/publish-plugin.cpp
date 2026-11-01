// The published surface, extracted from inside the compile.
//
// WHY THIS IS A THIRD SCHEME AND NOT A PORT.
//
//   interface.rs   renders a canonical string from arbitrary fields of clang's
//                  AST JSON, with an OMIT list of ten keys, each one added
//                  because a measurement caught it.
//   publish.c      walks libclang CURSORS, which expose no arbitrary node
//                  fields - so the keys differ and 026 had to earn its own
//                  validation against object bytes.
//   this           walks clang's own C++ AST inside the compiler, and renders
//                  with clang's own pretty printer.
//
// Three different renderings of one idea. That is the point: the claim under
// test is that a header's published surface is a property of the header, and a
// claim that survives three independent mechanisms is worth more than one that
// survives three runs of the same one.
//
// WHAT A PLUGIN BUYS, WHICH IS THE WHOLE REASON FOR IT.
//
// 030 measured the thing that closes every standalone route: a separate tool
// PARSES THE UNIT A SECOND TIME, and on libuv's median unit that second parse
// alone is 78-94% of the entire compile, with nothing extracted. The bar is
// 77.1%. No improvement to this project's own code can get under a floor that
// is already at the ceiling.
//
// A plugin shares the compile's parse. It pays only the walk, the rendering and
// the use-set - which 030 measured at 9-34% of a compile once publish.c's
// linear string sets were replaced with a hash index. That figure is arithmetic
// on measured shares, and arithmetic on measured shares is 0 for 4 in this
// repository. This is what tests it.
//
// It runs as AddAfterMainAction, so codegen still happens and the object is
// still written. "One parse, two products" is the claim, and the harness gates
// it the only way that means anything: THE OBJECT MUST BE BYTE-IDENTICAL with
// and without the plugin loaded.
//
// TWO DEFECTS THIS GETS FROM THE COMPILER RATHER THAN BY FIXING THEM.
//
//   - PrintingPolicy::AnonymousTagLocations = false. An anonymous member's type
//     is spelled `union (anonymous at /path/uv.h:1523:3)` by default, and a key
//     holding that moves when a header is reordered. 017 found it in the JSON
//     scheme and 026 found it again in the cursor scheme, where both had to
//     strip it out of a string. Here it is a switch on the compiler's own
//     printer.
//   - SourceManager::getExpansionLoc before asking which file a declaration is
//     in. 017's second silent defect was a macro hiding a declaration's file.
//     The main file is identified by FileID, not by comparing path strings.
#include "clang/AST/ASTConsumer.h"
#include "clang/AST/ASTContext.h"
#include "clang/AST/Decl.h"
#include "clang/AST/PrettyPrinter.h"
#include "clang/Basic/FileManager.h"
#include "clang/Basic/SourceManager.h"
#include "clang/Frontend/CompilerInstance.h"
#include "clang/Frontend/FrontendPluginRegistry.h"
#include "llvm/Support/raw_ostream.h"

#include <cctype>
#include <cstdio>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>

using namespace clang;

namespace {

// Insertion-ordered with a hash index, for the reason 030 measured: the order
// rows are emitted in must be a property of the header, and membership must not
// be a linear scan. Same shape as publish.c after its fix.
struct OrderedSet {
    std::vector<std::string> v;
    std::unordered_set<std::string> idx;

    bool has(const std::string &k) const { return idx.count(k) != 0; }
    bool add(const std::string &k)
    {
        if (k.empty() || idx.count(k))
            return false;
        idx.insert(k);
        v.push_back(k);
        return true;
    }
};

// Every identifier-shaped word in a string. The rendered declaration is a
// string and the only thing in it to match on is a word. Over-approximation
// costs a rebuild; the other direction ships a stale object. interface.rs and
// publish.c both make this trade and for the same reason.
static void addWords(OrderedSet &out, const std::string &text)
{
    size_t i = 0;
    while (i < text.size()) {
        unsigned char c = (unsigned char)text[i];
        if (std::isalpha(c) || c == '_') {
            size_t start = i;
            while (i < text.size() &&
                   (std::isalnum((unsigned char)text[i]) || text[i] == '_'))
                i++;
            out.add(text.substr(start, i - start));
        } else {
            i++;
        }
    }
}

struct Row {
    std::string name;
    std::string render;
    OrderedSet mentions;
    bool isUnit = false;
};

class PublishConsumer : public ASTConsumer {
    CompilerInstance &CI;
    std::string Root;
    std::string Out;
    // Emit every published row rather than the cited subset. Conservative by
    // construction - it can waste a rebuild and cannot miss one - and it is the
    // only way to tell a NAMING defect from a use-set difference, because both
    // this and 026 normally emit only what a unit cites. Gate 2 failed without
    // it and the diagnosis could not be made.
    bool Whole = false;

    std::vector<Row> rows;
    std::unordered_map<std::string, size_t> index;   // key: name + '\x1f' + unit
    unsigned anon = 0;
    std::string refused;

    Row &rowFor(const std::string &name, bool isUnit)
    {
        std::string key = name;
        key.push_back('\x1f');
        key.push_back(isUnit ? '1' : '0');
        auto it = index.find(key);
        if (it != index.end())
            return rows[it->second];
        index.emplace(key, rows.size());
        rows.emplace_back();
        rows.back().name = name;
        rows.back().isUnit = isUnit;
        return rows.back();
    }

    // Every name a unit could write to reach this declaration.
    //
    // Empty is a REFUSAL, not an omission: a declaration nobody can cite is one
    // nobody can be excluded from, which is a silent wrong answer waiting. 026
    // counted 29 of libuv's declarations that way before this was ported.
    //
    // An enum is reached through its CONSTANTS and essentially never through
    // its tag - a unit writes UV_HANDLE_CLOSING and the enum's own name appears
    // nowhere in it. 017 found that as a shipped silent failure.
    void publishNames(const Decl *D, OrderedSet &out)
    {
        if (const auto *ND = dyn_cast<NamedDecl>(D)) {
            std::string n = ND->getNameAsString();
            if (!n.empty())
                out.add(n);
        }
        if (const auto *TD = dyn_cast<TagDecl>(D)) {
            if (TD->getNameAsString().empty()) {
                // The compiler's own statement of which typedef owns an
                // unnamed tag. Pairing them by position would be a parser of
                // our own, which is principle 4's mistake.
                if (const TypedefNameDecl *TN =
                        TD->getTypedefNameForAnonDecl()) {
                    std::string n = TN->getNameAsString();
                    if (!n.empty())
                        out.add(n);
                }
            }
        }
        if (const auto *ED = dyn_cast<EnumDecl>(D))
            for (const EnumConstantDecl *EC : ED->enumerators())
                out.add(EC->getNameAsString());
    }

    void useSet(OrderedSet &used)
    {
        OrderedSet seed;
        for (const Row &r : rows) {
            if (!r.isUnit)
                continue;
            addWords(seed, r.name);
            for (const std::string &m : r.mentions.v)
                seed.add(m);
        }
        for (const Row &r : rows)
            if (!r.isUnit && seed.has(r.name))
                used.add(r.name);

        // Closed transitively: a cited declaration may name another, and a
        // change to that one reaches this unit through the first. Leaving the
        // closure out is a false negative, and a false negative ships.
        for (;;) {
            bool added = false;
            for (const Row &r : rows) {
                if (r.isUnit || !used.has(r.name))
                    continue;
                for (const std::string &w : r.mentions.v) {
                    if (used.has(w))
                        continue;
                    std::string key = w;
                    key.push_back('\x1f');
                    key.push_back('0');
                    if (index.count(key))
                        added |= used.add(w);
                }
            }
            if (!added)
                break;
        }
    }

public:
    PublishConsumer(CompilerInstance &CI, std::string Root, std::string Out,
                    bool Whole)
        : CI(CI), Root(std::move(Root)), Out(std::move(Out)), Whole(Whole)
    {
    }

    void HandleTranslationUnit(ASTContext &Ctx) override
    {
        SourceManager &SM = Ctx.getSourceManager();
        FileID mainID = SM.getMainFileID();

        PrintingPolicy pp(Ctx.getLangOpts());
        pp.TerseOutput = false;          // bodies included: an inline function
                                         // publishes its body, because the body
                                         // is inlined into every caller
        pp.AnonymousTagLocations = false;   // the position leak, switched off
                                            // at the source
        pp.PolishForDeclaration = false;

        for (const Decl *D : Ctx.getTranslationUnitDecl()->decls()) {
            SourceLocation loc = D->getLocation();
            if (loc.isInvalid())
                continue;
            // Expansion location, so a macro cannot hide which file a
            // declaration is in - 017's second silent defect.
            FileID fid = SM.getFileID(SM.getExpansionLoc(loc));
            if (fid.isInvalid())
                continue;
            bool isUnit = (fid == mainID);
            if (!isUnit) {
                // By name rather than through FileEntry: the FileEntry accessors
                // have changed return type across recent clang releases and the
                // name is all this needs.
                llvm::StringRef fname = SM.getFilename(SM.getExpansionLoc(loc));
                if (fname.empty())
                    continue;
                std::string path = fname.str();
                if (path.compare(0, Root.size(), Root) != 0)
                    continue;      // outside the project; the toolchain version
                                   // stands for it, as 019's sixth safety case
                                   // says
            }

            OrderedSet names;
            if (isUnit) {
                // A declaration in the .c file is published to nobody - it is
                // hashed wholesale into the unit's own identity - so there is
                // nothing to cite and nothing to be excluded from. Applying the
                // naming requirement here is what made 026 refuse five libuv
                // units over a bare _Static_assert.
                names.add("<own>");
            } else {
                publishNames(D, names);
            }
            if (names.v.empty()) {
                anon++;
                if (refused.empty())
                    refused = std::string("an unnamed ") + D->getDeclKindName() +
                              " in a header publishes no name a unit could cite";
                continue;
            }

            std::string text;
            llvm::raw_string_ostream os(text);
            D->print(os, pp);
            os.flush();

            OrderedSet mentions;
            addWords(mentions, text);

            // Fold the same body under every name, which is what interface.rs
            // does: a typedef'd anonymous tag gets both, every constant of a
            // flag enum gets the whole enum. Imprecise in the direction that
            // costs a rebuild.
            for (const std::string &nm : names.v) {
                Row &r = rowFor(nm, isUnit);
                for (const std::string &m : mentions.v)
                    r.mentions.add(m);
                r.render += text;
            }
        }

        if (!refused.empty()) {
            llvm::errs() << "librarian-publish: " << refused
                         << ", so it cannot be keyed precisely\n";
            // Unknown is never "unchanged": refuse rather than publish a
            // shorter list. A custom id, so this does not depend on which
            // diagnostic header a given clang release puts err_fe_* in.
            DiagnosticsEngine &DE = CI.getDiagnostics();
            DE.Report(DE.getCustomDiagID(DiagnosticsEngine::Error,
                                         "librarian-publish refused this unit: "
                                         "%0"))
                << refused;
            return;
        }

        OrderedSet used;
        if (!Whole)
            useSet(used);

        FILE *f = Out == "-" ? stdout : fopen(Out.c_str(), "w");
        if (!f) {
            llvm::errs() << "librarian-publish: cannot write " << Out << "\n";
            return;
        }
        for (const Row &r : rows) {
            if (r.isUnit)
                fprintf(f, "UNIT\t%s\t%s\n", r.name.c_str(), r.render.c_str());
            else if (Whole || used.has(r.name))
                fprintf(f, "PUB\t%s\t%s\n", r.name.c_str(), r.render.c_str());
        }
        if (anon)
            fprintf(f, "ANON\t%u\tdeclarations with no citable name\n", anon);
        if (f != stdout)
            fclose(f);
    }
};

class PublishAction : public PluginASTAction {
    std::string Root = ".";
    std::string Out = "-";
    bool Whole = false;

protected:
    std::unique_ptr<ASTConsumer> CreateASTConsumer(CompilerInstance &CI,
                                                   llvm::StringRef) override
    {
        return std::make_unique<PublishConsumer>(CI, Root, Out, Whole);
    }

    bool ParseArgs(const CompilerInstance &CI,
                   const std::vector<std::string> &args) override
    {
        for (const std::string &a : args) {
            if (a.rfind("root=", 0) == 0)
                Root = a.substr(5);
            else if (a.rfind("out=", 0) == 0)
                Out = a.substr(4);
            else if (a == "whole=1")
                Whole = true;
            else {
                llvm::errs() << "librarian-publish: unknown argument " << a
                             << "\n";
                return false;
            }
        }
        if (Root == ".") {
            llvm::errs() << "librarian-publish: root= is required; without it "
                            "every system header would be treated as ours\n";
            return false;
        }
        return true;
    }

    // After the main action, so codegen still runs and the object is still
    // written. The harness gates that claim by comparing object bytes with and
    // without this plugin loaded.
    PluginASTAction::ActionType getActionType() override
    {
        return AddAfterMainAction;
    }
};

}   // namespace

static FrontendPluginRegistry::Add<PublishAction>
    X("librarian-publish", "extract the published surface during the compile");
