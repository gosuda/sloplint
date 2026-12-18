#include <stdlib.h>

static int retries;

@interface RetryPolicy
+ (int)budget;
@end

@implementation RetryPolicy
+ (int)budget {
    const char *raw = getenv("MAX_RETRIES");
    retries = raw == NULL ? 3 : atoi(raw);
    return retries;
}
@end
