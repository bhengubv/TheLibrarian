pub const LIMIT: i32 = 10;

fn helper(a: i32) -> i32 {
    a
}

pub fn add(a: i32, b: i32) -> i32 {
    helper(a) + b
}

pub fn scaled(n: i32) -> i32 {
    n * LIMIT
}
