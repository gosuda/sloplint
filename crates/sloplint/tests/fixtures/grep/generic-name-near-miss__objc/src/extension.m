__attribute__((objc_root_class))
@interface Ledger
- (void)postEntry;
@end

@interface Ledger ()
- (void)process:(int)count withLimit:(int)limit;
+ (void)helper;
@end

@implementation Ledger
- (void)postEntry {}
- (void)process:(int)count withLimit:(int)limit {}
+ (void)helper {}
@end
