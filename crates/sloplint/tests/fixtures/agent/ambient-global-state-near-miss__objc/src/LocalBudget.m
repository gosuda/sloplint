#include <stdlib.h>

static int retries;

int NextBudget(int retries) {
    return ++retries;
}

int DefaultBudget(void) {
    return retries;
}

@interface LocalBudget
- (LocalBudget *)resolved;
+ (int)adjust:(int)retries;
+ (int)configured;
+ (int)recover;
+ (int)countLive:(id)items;
@end

@implementation LocalBudget
- (LocalBudget *)resolved {
    return self;
}

+ (int)adjust:(int)retries {
    retries += getenv("RETRY_ONCE") != NULL;
    return retries;
}

+ (int)configured {
    int retries = 3;
    if (getenv("NO_RETRIES")) {
        retries = 0;
    }
    return retries;
}

+ (int)recover {
    @try {
        return [self configured];
    } @catch (LocalBudget *retries) {
        retries = 0;
        return 0;
    }
}

+ (int)countLive:(id)items {
    int live = 0;
    for (LocalBudget *retries in items) {
        retries = [retries resolved];
        live += retries != 0;
    }
    return live;
}
@end
