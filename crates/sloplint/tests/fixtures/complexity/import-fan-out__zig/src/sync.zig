const clap = @import("clap");
const zap = @import("zap");
const httpz = @import("httpz");
const zigimg = @import("zigimg");
const zmath = @import("zmath");
const ziglyph = @import("ziglyph");
const known_folders = @import("known-folders");
const sqlite = @import("sqlite");
const pg = @import("pg");
const network = @import("network");
const datetime = @import("datetime");
const uuid = @import("uuid");
const yaml = @import("yaml");
const toml = @import("toml");
const regex = @import("regex");

pub fn syncCount() u32 {
    return 1;
}
