__attribute__((objc_root_class))
@interface Journal
- (void)process:(int)count;
@end

__attribute__((objc_root_class))
@interface Batch
+ (void)process:(int)count;
@end

@interface Batch ()
- (void)process:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#elif BATCH_CAP
    withCap:(int)cap
#else
    withFloor:(int)floor
#endif
;
+ (void)handle:(int)count
#ifdef BATCH_TRACE
    withTrace:(int)trace
#endif
;
@end

@implementation Batch
- (void)process:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#elif BATCH_CAP
    withCap:(int)cap
#else
    withFloor:(int)floor
#endif
{}
+ (void)handle:(int)count
#ifdef BATCH_TRACE
    withTrace:(int)trace
#endif
{}
@end
