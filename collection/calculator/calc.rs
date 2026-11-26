// A basic arithmetic calculator, in Rust.
//
// `println!` matching a format against its arguments is what makes this row
// about Rust rather than about the shared machine-code encoder: Go refuses to
// mix operand types, Swift applies the separator its own `print` documents,
// and Rust counts the `{}` holes.
fn main() {
    println!("librarian calculator");
    println!("7 + 5 = {}", 7 + 5);
    println!("7 - 5 = {}", 7 - 5);
    println!("7 * 5 = {}", 7 * 5);
    println!("7 / 5 = {}", 7 / 5);
}
