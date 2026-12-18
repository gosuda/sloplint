package probe

classify :: proc(v: int) -> int {
    out := 0
    if v < 0 {
        out = -1
    } else {
        out = 1
    }
    return out
}

grade :: proc(v: int) -> int {
    if v > 90 {
        return 3
    } else if v > 50 {
        return 2
    } else {
        return 1
    }
}

build :: proc(flag: bool) -> int {
    if flag {
        return 1
    } else {
        x := 2
        return x
    }
}

double :: proc(v: ^int) {
    v^ *= 2
}

cleanup_before_return :: proc(stop: bool) -> int {
    v := 1
    if stop {
        return 0
    } else {
        defer double(&v)
        v += 2
    }
    return v
}

conditional_cleanup :: proc(stop: bool) -> int {
    v := 1
    if stop {
        return 0
    } else {
        when false {
            v = 0
        } else {
            defer { v *= 2 }
        }
        v += 2
    }
    return v
}

local_context :: proc(stop: bool) -> int {
    context.user_index = 7
    if stop {
        return 0
    } else {
        context.user_index += 2
    }
    return context.user_index
}

local_fields :: proc(stop: bool) -> int {
    left := 10
    if stop {
        return 0
    } else {
        using pair := struct {left: int}{3}
        assert(left == 3)
    }
    return left
}
