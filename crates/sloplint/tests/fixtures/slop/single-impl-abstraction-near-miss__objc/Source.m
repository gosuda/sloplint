__attribute__((objc_root_class))
@interface Book
@end
@implementation Book
@end
@protocol Bound
- (void)render;
@end
@interface Chapter : Book <Bound>
@end
@implementation Chapter
- (void)render {}
@end
