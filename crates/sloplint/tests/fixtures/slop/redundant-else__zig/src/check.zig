pub fn check(x: bool) void {
    if (x) {
        return;
    } else {
        foo();
    }
}

fn foo() void {}

test "guarded loop exits" {
    for ([_]u8{ 0, 1, 2 }) |n| {
        if (n == 0) continue else {
            foo();
        }
        if (n == 2) {
            break;
        } else foo();
    }
}

pub fn increment(skip: bool, count: *u32) void {
    if (skip) {
        return;
    } else {
        count.* += 1;
    }
}
