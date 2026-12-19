package probe

import "core:testing"
import clock "core:time"

FakeClock :: struct {
    sleep: proc(int),
}

skip :: proc(_: int) {}

@(test)
shadows :: proc(t: ^testing.T) {
    clock.sleep(1)
    wait :: proc(clock: FakeClock) {
        clock.sleep(1)
    }
    fake := FakeClock{sleep = skip}
    wait(fake)
    {
        clock := fake
        clock.sleep(1)
    }
    if clock := fake; clock.sleep != nil {
        clock.sleep(1)
    }
    clocks := []FakeClock{fake}
    for clock in clocks {
        clock.sleep(1)
    }
    clock.sleep(1)
}
