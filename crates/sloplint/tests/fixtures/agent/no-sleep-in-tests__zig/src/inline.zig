const library = @import("std");

fn pause() !void {
    try library.Io.sleep(library.testing.io, .fromMilliseconds(10), .awake);
}

test "wait for a refresh" {
    try library.Io.sleep(library.testing.io, .fromMilliseconds(10), .awake);
}
