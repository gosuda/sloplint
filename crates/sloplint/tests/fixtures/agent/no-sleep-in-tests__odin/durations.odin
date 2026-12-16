package probe

import "core:testing"
import "core:time"

@(test)
durations :: proc(t: ^testing.T) {
    time.sleep(0)
    time.sleep(0 * time.Second)
    time.sleep(time.Second * (0))
    time.sleep(d = +0)
    time.sleep(0x00)
    time.sleep(0.0)
    time.sleep(0 * time.Second + time.Nanosecond)
    delay := time.Millisecond
    time.sleep(delay)
    time.sleep(10 * time.Microsecond)
}
