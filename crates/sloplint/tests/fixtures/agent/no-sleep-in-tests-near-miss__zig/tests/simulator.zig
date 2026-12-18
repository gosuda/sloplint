pub const testing = struct {
    pub var now: u64 = 0;
    pub const io = &now;
};

pub const Io = struct {
    pub const Duration = struct {
        pub fn fromMilliseconds(delay: u64) u64 {
            return delay;
        }
    };

    pub fn sleep(now: *u64, delay: u64, _: enum { awake }) !void {
        now.* += delay;
    }
};
