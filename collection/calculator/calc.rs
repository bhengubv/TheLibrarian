// A calculator you can actually use, in Rust.
//
// Reads a number, an operator and a number, one per line, and applies THAT
// operator.
//
// RUST'S READ IS THREE STATEMENTS AND THAT IS NOT CEREMONY. `read_line`
// appends into a buffer you own - hence `let mut` and `&mut` - and it gives
// you TEXT. Turning text into a number is `.parse()`, a step of its own, and
// `.unwrap()` is where a Rust programmer says what should happen if either
// fails. Lowered here, `read_line` becomes a bounded `scanf("%63s")` and
// `.parse()` becomes `atoi`; neither can raise, so a bad number is zero
// where Rust would panic. Said rather than hidden.
//
// AND THE OPERATOR NEEDS NO `.parse()`, which is the whole reason the parse
// is a step of its own: `chosen.trim()` is already the `&str` to compare.
//
// `==` ON `&str` COMPARES TEXT, which is also true in Kotlin, Swift, Go and
// Python and is NOT true in Java - where `==` compares references and the
// Java file beside this one has to write `op.equals("+")`. One operator, and
// the ten do not agree about it.
//
// WHAT IT CHECKS BEFORE IT DIVIDES. A divisor of zero is a hardware fault on
// the machine side and an exception on the virtual machines - not a wrong
// answer - so it is caught before it happens, which is what the C file beside
// this one has always done. The seven files that could not do this until now
// had no way to ask whether a number is zero: the only comparison the two
// lowered forms had was on TEXT. They compare numbers too now.
fn main() {
    let mut first = String::new();
    std::io::stdin().read_line(&mut first).unwrap();
    let a: i32 = first.trim().parse().unwrap();

    let mut chosen = String::new();
    std::io::stdin().read_line(&mut chosen).unwrap();
    let op = chosen.trim();

    let mut second = String::new();
    std::io::stdin().read_line(&mut second).unwrap();
    let b: i32 = second.trim().parse().unwrap();

    if op == "+" {
        println!("{} + {} = {}", a, b, a + b);
    } else if op == "-" {
        println!("{} - {} = {}", a, b, a - b);
    } else if op == "*" {
        println!("{} * {} = {}", a, b, a * b);
    } else if op == "/" {
        if b == 0 {
            println!("cannot divide by zero");
        } else {
            println!("{} / {} = {}", a, b, a / b);
        }
    } else {
        println!("{} is not an operator I know", op);
    }
}
