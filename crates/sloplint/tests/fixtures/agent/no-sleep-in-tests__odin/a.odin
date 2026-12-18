package probe

import "core:time"

@(test)
wait_for_worker :: proc() {
    time.sleep(time.Second)
}

poll :: proc() {
    time.sleep(time.Second)
}
