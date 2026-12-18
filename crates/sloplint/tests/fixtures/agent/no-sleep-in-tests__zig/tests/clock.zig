const std = @import("std");

test "settle" {
    try std.Io.sleep(std.testing.io, std.Io.Duration.fromMilliseconds(10), .awake);
    try std.testing.io.sleep(.fromNanoseconds(1), .awake);
}

test "constant clocks" {
    const clock = std.Io.Clock.awake;
    try std.Io.sleep(std.testing.io, std.Io.Duration.fromMilliseconds(10), clock);
    const other = (boot);
    try std.testing.io.sleep(.fromNanoseconds(1), other);
}

const boot: std.Io.Clock = .boot;

test "positive durations" {
    const delay = std.Io.Duration.fromMicroseconds(1);
    try std.Io.sleep(std.testing.io, delay, .awake);
    var count: i64 = 0;
    count += 1;
    try std.testing.io.sleep(.fromMilliseconds(count), .awake);
}

const Retry = struct {
    const delay = std.Io.Duration.fromMilliseconds(5);

    test "container constant" {
        try std.testing.io.sleep(delay, .awake);
    }
};

test {
    _ = Retry;
}
