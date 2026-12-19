package probe

load_value :: proc() -> (int, bool) {
    return 1, true
}

fetch_data :: proc() -> (v: int, ok: bool) {
	v = load_value() or_return
	return v, true
}
