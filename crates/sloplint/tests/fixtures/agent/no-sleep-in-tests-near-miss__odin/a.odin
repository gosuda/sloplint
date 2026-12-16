package probe

import "core:time"

poll :: proc() {
    time.sleep(time.Second)
}

@(test)
check_math :: proc() {
    assert(1 + 1 == 2, "sanity")
}
