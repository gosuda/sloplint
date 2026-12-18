const std = @import("simulator.zig");

test "virtual time" {
    try std.Io.sleep(std.testing.io, std.Io.Duration.fromMilliseconds(10), .awake);
}
