__attribute__((objc_root_class))
@interface Batch
- (void)process:(int)count;
- (void)handle:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#endif
;
@end

@interface Batch ()
- (void)process:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#endif
;
- (void)handle:(int)count;
- (void)perform:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#endif
;
- (void)manage:(int)count
#ifdef BATCH_LIMIT
    withLimit:(int)limit
#endif
;
- (void)util:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#endif
;
@end

@implementation Batch
- (void)process:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#endif
{}
- (void)handle:(int)count {}
+ (void)perform:(int)count
#if BATCH_LIMIT
    withLimit:(int)limit
#endif
{}
- (void)manage:(int)count
#ifndef BATCH_LIMIT
    withLimit:(int)limit
#endif
{}
- (void)util:(int)count withLimit:(int)limit {}
@end
