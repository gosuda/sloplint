__attribute__((objc_root_class))
@interface Root
@end
@implementation Root
@end

@protocol Shape
- (void)draw;
@end
@interface Circle : Root <Shape>
@end
@implementation Circle
- (void)draw {}
@end
@interface Square : Root <Shape>
@end
@implementation Square
- (void)draw {}
@end