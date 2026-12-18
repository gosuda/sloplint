__attribute__((objc_root_class))
@interface NSObject
@end
@implementation NSObject
@end
@protocol P
- (void)m;
@end
@interface A : NSObject <P>
@end
@implementation A
- (void)m {}
@end
