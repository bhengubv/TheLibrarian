# Decisions

Settled calls, newest first. A decision recorded here is acted on without being
re-litigated. If one turns out to be wrong it is superseded by a new entry, not
quietly edited.

---

## 2026-10-27 — MIT, and private for now

MIT licence from the first commit, repository private while the concept settles.

Permissive was chosen over copyleft deliberately. The value here is the method,
not any one implementation, and the method spreads faster if nobody has to ask a
lawyer first. Licensing at the start also means the repository can be opened
later without relicensing or chasing contributors for consent.

## 2026-10-27 — The project is called TheLibrarian

The guiding image is the librarian of Alexandria and of Timbuktu: polyglot by
nature, recognises what is already held by substance rather than by arrival date,
keeps a catalogue that persists and grows, answers a query instead of processing a
batch, records the loss in every translation, keeps the marginalia attached to the
work.

A translator only converts. A librarian knows.

## 2026-10-27 — Documentation first

The repository starts as documents. Nothing is implemented until the concept and
the contracts are written down and agreed.

## 2026-10-27 — Six modules, and the Catalogue is the product

Assessments, Benchmarking and Compilations were the original three. Catalogue,
Collection and Marginalia were added because the first three assess, measure and
compile but none of them *remembers* — and without memory this is a test harness
with a good name, not a librarian.

## 2026-10-27 — Ten languages from the start, not one

**Rejected:** prove the loop on one language first, then widen.

**Reason:** an architecture built around one language becomes the shape of the
whole system, and every language after it arrives as a special case bolted on.
Four days of success buys a trap. Thirty days of resistance buys a design that
generalises.

The range is C, C++, C#, Rust, Kotlin, Python, Java, Swift, ArkTS, Go — chosen
for diversity of compilation model rather than popularity.

## 2026-10-27 — Prove against the extremes, not the middle

C and ArkTS are brought up together, being the two furthest apart in the range.
If the contract survives both simultaneously, everything between them is free.
Starting with the comfortable middle means the extremes break the design in week
four, when it is expensive to change.

This is not a retreat to one language. It is two, chosen to be maximally hostile
to each other.

## 2026-10-27 — ArkTS for OpenHarmony; Cangjie tracked, not slotted

ArkTS is OpenHarmony's application language today. Cangjie is the newer language
being pushed for the later HarmonyOS line and will matter in a couple of years.
Worth tracking; not worth a slot yet.

## 2026-10-27 — Go is the control, not a popularity pick

Go's toolchain already recognises work by content rather than timestamp, and its
compiler is self-hosted rather than built on a shared backend. It is therefore a
known-good upper bound: if TheLibrarian cannot match Go on Go's own terms, we
learn it early and against a target that has already solved the problem.

## 2026-10-27 — Three gates, in from the first line of code

Determinism, variance and two-axis measurement. Each will sink the project if
added later. See [BENCHMARKING.md](BENCHMARKING.md).

## 2026-10-27 — The honest/imposed taxonomy lives in the module

Assessments classifies limits itself rather than leaving the call to whoever is
at the keyboard. Imposed limits — price-tier segmentation, access walls, unwired
units, conservative defaults — are proposed for lifting. Physical limits —
thermal and power protection, binning, bandwidth, topology — are respected.

Lifting an imposed cap is not abuse: the capability was bought. Lifting a thermal
protection is not liberation, it is destroying a device.

## 2026-10-27 — Time is never a primitive

Identity of content throughout. No layer of this system may use a timestamp to
decide whether work is needed.

## 2026-10-27 — Single machine first, shared shelf later

No remote or distributed catalogue yet. The identity scheme is what makes sharing
possible, so identity is the prerequisite and distribution is not a parallel
track.
