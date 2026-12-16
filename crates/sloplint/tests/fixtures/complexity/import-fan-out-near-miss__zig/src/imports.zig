const m01 = @import("mod01");
const m02 = @import("mod02");
const m03 = @import("mod03");
const m04 = @import("mod04");
const m05 = @import("mod05");
const m06 = @import("mod06");
const m07 = @import("mod07");
const m08 = @import("mod08");
const m09 = @import("mod09");
const m10 = @import("mod10");
const m11 = @import("mod11");
const m12 = @import("mod12");
const m13 = @import("mod13");
const m14 = @import("mod14");
const duplicate = @import("mod14").Item;
const std = @import("std");
const builtin = @import("builtin");
const root = @import("root");
const model = @import("model.zig");
const limits: u32 = @import("limits.zon");
pub const Topic = @import("topics").Topic;

pub fn load() void {
    _ = @import("local-only");
}

pub fn dummy() void {}
