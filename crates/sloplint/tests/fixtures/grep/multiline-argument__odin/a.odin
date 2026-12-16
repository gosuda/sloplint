package probe

compute :: proc(vals: [dynamic]int) -> int {
    total := 0
    for v in vals {
        total += v
    }
    return total
}

run :: proc() {
    compute(
        [dynamic]int{
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            8,
            9,
            10,
            11,
            12,
            13,
            14,
            15,
            16,
            17,
        },
    )
}

bind_ok :: proc() {
    vals := [dynamic]int{1, 2, 3}
    _ = vals
}

Config :: struct { host: string, port: int }

configure :: proc(c: Config) -> string {
    return c.host
}

start_server :: proc() {
    addr := configure(
        Config{
            host = "localhost",
            port = 8080,
        },
    )
    _ = addr
}
