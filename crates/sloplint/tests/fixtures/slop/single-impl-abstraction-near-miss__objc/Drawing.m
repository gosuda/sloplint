__attribute__((objc_root_class))
@interface DrawingRoot
@end
@implementation DrawingRoot
@end
@protocol Renderable
- (void)render;
@end
@interface Page : DrawingRoot <Renderable>
@end
@implementation Page
- (void)render {}
@end
@interface Cover : Page
@end
@implementation Cover
- (void)render {}
@end
