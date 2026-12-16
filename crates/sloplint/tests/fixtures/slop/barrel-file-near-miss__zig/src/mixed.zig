pub const Item = @import("bridge.zig").Item;

pub fn empty() Item {
    return .{ .id = 0 };
}
