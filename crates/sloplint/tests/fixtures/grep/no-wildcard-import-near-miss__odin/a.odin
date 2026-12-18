package probe

import "core:fmt"
import "core:strings"

run :: proc() -> string {
    using strings
    s := trim("  padded  ", " ")
    fmt.println(s)
    return s
}
