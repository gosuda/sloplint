@interface Accumulator : NSObject
- (int)totalOf:(NSArray *)numbers;
@end

int Run(Accumulator *acc) {
    return [acc totalOf:@[
        @1,
        @2,
        @3,
        @4,
        @5,
        @6,
        @7,
        @8,
        @9,
        @10,
        @11,
        @12,
        @13,
        @14,
        @15
    ]];
}
