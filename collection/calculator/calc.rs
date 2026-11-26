// A calculator you can actually use, in Rust.
//
// Reads two numbers, one per line, and prints all four results.
//
// THREE STATEMENTS TO READ ONE NUMBER, because that is what Rust's standard
// library gives you: make a buffer you own, let `read_line` append into it,
// then parse it. There is no `read_int` in `std` - every tighter version is
// somebody's crate - so this is the real spelling rather than a shorter one
// invented for the compiler.
//
// `&mut` is not decoration: `read_line` writes into a buffer you own and Rust
// will not let it be borrowed any other way. `.unwrap()` is where the
// programmer says what happens when the read fails; ours lowers to the C
// library's `scanf`, which has no way to raise, and that difference is
// recorded rather than hidden.
//
// WHY IT DOES NOT ASK WHICH OPERATOR, where the C, C++ and C# calculators
// beside it do: choosing after reading needs a comparison and a branch, and
// the form this compiles to has neither. A gap in the compiler, written down.
fn main() {
    let mut first = String::new();
    std::io::stdin().read_line(&mut first).unwrap();
    let a: i32 = first.trim().parse().unwrap();

    let mut second = String::new();
    std::io::stdin().read_line(&mut second).unwrap();
    let b: i32 = second.trim().parse().unwrap();

    println!("{} + {} = {}", a, b, a + b);
    println!("{} - {} = {}", a, b, a - b);
    println!("{} * {} = {}", a, b, a * b);
    println!("{} / {} = {}", a, b, a / b);
}
