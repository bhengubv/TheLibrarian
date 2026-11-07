use std::collections::HashMap;

pub fn add(a: i32, b: i32) -> i32 {
    helper(a) + b
}

fn helper(a: i32) -> i32 {
    a
}

pub fn table() -> HashMap<&'static str, i32> {
    let mut m = HashMap::new();
    m.insert("one", 1);
    m.insert("two", 2);
    m.insert("three", 3);
    m
}
