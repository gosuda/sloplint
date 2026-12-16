__attribute__((objc_root_class))
@interface InternalStore
@end
@interface InternalStore ()
- echo:value;
@end
@implementation InternalStore
- echo:value { return value; }
@end
