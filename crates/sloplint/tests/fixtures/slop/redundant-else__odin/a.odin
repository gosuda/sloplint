package probe

handle :: proc(stop: bool) -> int {
    if stop {
        return 1
    } else {
        return 2
    }
}

feed :: proc(vals: []int) {
    for v in vals {
        if v < 0 {
            continue
        } else {
            consume(v)
        }
    }
}

consume :: proc(v: int) {
    _ = v
}

nested_cleanup :: proc(stop: bool) -> int {
    v := 0
    if stop {
        return 0
    } else {
        v = context.user_index
        when true {
            {
                defer { v *= 2 }
                v += 2
            }
        }
    }
    return v
}
