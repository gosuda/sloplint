package probe

handle :: proc(x: int) -> int {
    return x + 1
}

private :: "Use reserve_cents instead"

@(deprecated = private)
perform :: proc() {}

@(deprecated = private, private = "file")
process :: proc() {}
