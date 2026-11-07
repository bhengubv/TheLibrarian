mod library;

fn main() {
    println!("{}", library::add(1, 2) + library::table().len() as i32);
}
