pub fn chain(x: bool, y: bool) void {
    if (x) {
        return;
    } else if (y) {
        foo();
    }
}

pub fn guard(x: bool) void {
    if (x) {
        foo();
    } else {
        bar();
    }
}

pub fn scoped(x: bool) void {
    if (x) {
        return;
    } else {
        const tmp = x;
        _ = tmp;
        foo();
    }
}

pub fn with_payload(x: ?u32) void {
    if (x) |v| {
        _ = v;
        return;
    } else {
        foo();
    }
}

pub fn localBreak(x: bool) void {
    if (x) done: {
        break :done;
    } else {
        foo();
    }
}

pub fn labeledElse(x: bool) void {
    if (x) {
        return;
    } else done: {
        foo();
        break :done;
    }
}

pub fn deferred(x: bool) void {
    if (x) {
        return;
    } else {
        defer foo();
    }
    bar();
}

pub fn conditional(x: bool, y: bool) void {
    if (x) {
        if (y) return;
    } else {
        foo();
    }
}

pub fn empty(x: bool) void {
    if (x) {
        return;
    } else {}
}

fn foo() void {}

fn bar() void {}
