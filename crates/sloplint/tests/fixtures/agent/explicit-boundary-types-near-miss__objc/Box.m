__attribute__((objc_root_class))
@interface Service
- (id)echo:(id)value;
@end
@implementation Service
- (id)echo:(id)value { return value; }
@end
