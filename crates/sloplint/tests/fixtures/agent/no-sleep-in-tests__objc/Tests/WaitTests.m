#import <Foundation/Foundation.h>

void WaitForWorker(void) {
    [NSThread sleepForTimeInterval:0.1];
}

void WaitForDuration(NSTimeInterval delay, NSDate *date) {
    [NSThread sleepForTimeInterval:0];
    [NSThread sleepForTimeInterval:(-0.0f)];
    [NSThread sleepForTimeInterval:0e5];
    [NSThread sleepForTimeInterval:0x0f];
    [NSThread sleepForTimeInterval:delay];
    [NSThread sleepUntilDate:date];
}

void WaitWithClock(id fakeClock) {
    {
        id NSThread = fakeClock;
        [NSThread sleepForTimeInterval:1];
    }
    [NSThread sleepForTimeInterval:1];
}

void WaitWithArgument(id NSThread, NSDate *date) {
    [NSThread sleepUntilDate:date];
}

void WaitForSignedDuration(NSTimeInterval delay) {
    [NSThread sleepForTimeInterval:-1];
    [NSThread sleepForTimeInterval:(+(-0.25f))];
    [NSThread sleepForTimeInterval:-(0x1.fp-4)];
    [NSThread sleepForTimeInterval:-0x0f];
    [NSThread sleepForTimeInterval:-0U];
    [NSThread sleepForTimeInterval:-0x80000000LL];
    [NSThread sleepForTimeInterval:-4294967295];
    [NSThread sleepForTimeInterval:-(-1)];
    [NSThread sleepForTimeInterval:-1U];
    [NSThread sleepForTimeInterval:-0xffffffff];
    [NSThread sleepForTimeInterval:-delay];
    [NSThread sleepForTimeInterval:-1 + 2];
    [NSThread sleepForTimeInterval:-0x8000000000000000];
}
