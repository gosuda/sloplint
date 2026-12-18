@interface Cursor
- (int)isHidden;
+ (void)skipHidden:(id)items;
@end

@implementation Cursor
static Cursor *current;

- (int)isHidden {
    return 0;
}

+ (void)skipHidden:(id)items {
    for (current in items) {
        if ([current isHidden]) {
            current = 0;
        }
    }
}
@end
