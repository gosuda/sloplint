@interface Queue
- (void)enqueue:(int)count;
- (void)prepare:(int)slot;
@end

@implementation Queue
static int pending;

- (void)enqueue:(int)count {
    for (int pending = 0; pending < count; ++pending) {
        [self prepare:pending];
    }
    pending += count;
}

- (void)prepare:(int)slot {
    (void)slot;
}
@end
