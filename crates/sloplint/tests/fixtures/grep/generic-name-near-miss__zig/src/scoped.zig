pub fn bucketCount() u8 {
    const Index = struct {
        pub const Bucket = struct {
            pub fn handle() u8 {
                return 1;
            }
        };
    };
    return Index.Bucket.handle();
}
