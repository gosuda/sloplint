__attribute__((objc_root_class))
@interface CacheBase
@end
@implementation CacheBase
@end
@protocol Caching
- (void)clear;
@end
@interface Disk : CacheBase <Caching>
@end
@implementation Disk
- (void)clear {}
@end
