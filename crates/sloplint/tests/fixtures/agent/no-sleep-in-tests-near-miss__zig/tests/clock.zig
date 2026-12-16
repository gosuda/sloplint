const std = @import("std");

test "no delay" {
    try std.Io.sleep(std.testing.io, std.Io.Duration.fromMilliseconds(0), .awake);
    try std.Io.sleep(std.testing.io, std.Io.Duration.zero, .awake);
    try std.testing.io.sleep(.fromNanoseconds(0x0_0), .awake);
    try std.testing.io.sleep(.{ .nanoseconds = 0 }, .awake);
    try std.testing.io.sleep(.zero, .awake);
}

fn waitOnInjectedClock(io: std.Io) !void {
    try std.Io.sleep(io, std.Io.Duration.fromMilliseconds(10), .awake);
}

test "constant zero delays" {
    const delay = std.Io.Duration.fromMilliseconds(0);
    try std.Io.sleep(std.testing.io, delay, .awake);
    const count = 0x0_0;
    const ns = (count);
    const duration: std.Io.Duration = .{ .nanoseconds = ns };
    try std.testing.io.sleep(.fromSeconds(count), .real);
    try std.testing.io.sleep(duration, .awake);
    const clock = std.Io.Clock.awake;
    try std.testing.io.sleep(delay, clock);
}

fn waitOnSelectedClock(clock: std.Io.Clock) !void {
    const selected = clock;
    try std.testing.io.sleep(.fromNanoseconds(1), selected);
}

const Retry = struct {
    const pause = std.Io.Duration.fromMilliseconds(0);

    test "container zero constant" {
        try std.testing.io.sleep(pause, .awake);
    }
};

test "file constant zero delay" {
    try std.testing.io.sleep(settle, .awake);
}

const settle = std.Io.Duration.zero;

test {
    _ = Retry;
}
