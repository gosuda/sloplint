__attribute__((objc_root_class))
@interface Ledger
- (void)process:(int)count withLimit:(int)limit;
+ (void)helper;
- (void)handle;
@end

@interface Ledger ()
- (void)handle;
- (void)util;
- (void)perform;
@end

@implementation Ledger
- (void)process:(int)count withLimit:(int)limit {}
+ (void)helper {}
- (void)handle {}
+ (void)util {}
- (void)perform:(int)step {}
@end
