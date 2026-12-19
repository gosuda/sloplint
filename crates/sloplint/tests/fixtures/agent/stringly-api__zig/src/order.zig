pub fn process_order(a: bool, b: bool, c: bool) bool {
    return a and b and c;
}

pub fn bounds(left: u32, right: u32, margin: u32) bool {
    return left + margin < right;
}
