__attribute__((objc_root_class))
@interface Book
@end
@interface Chapter : Book
@end
@interface Preface : Chapter
@end
@implementation Preface
- (void)render {}
@end
