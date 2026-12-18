package probe

import "core:fmt"

estimate :: proc(value: f64, residual: ^f64) -> (f64, ^f64) {
	return value, residual
}

bounds :: proc(value: f64) -> (abs: Maybe(f64), rel: Maybe(f64)) {
	return value, nil
}

spread :: proc(residual: ^f64) -> (lower, upper: ^f64) {
	return residual, residual
}

pick :: proc(residual: ^f64) -> ^f64 {
	return residual
}

trace_estimate :: proc(residual: ^f64) -> ^f64 {
	_, err := estimate(2, residual)
	if err != nil {
		fmt.eprintln(err^)
		return err
	}
	return nil
}

trace_bounds :: proc(value: f64) {
	if abs_err, _ := bounds(value); abs_err != nil {}
}

trace_spread :: proc(residual: ^f64) -> ^f64 {
	lower_err, upper_err := spread(residual)
	if lower_err != nil {
		fmt.eprintln(lower_err^)
		return lower_err
	}
	return upper_err
}

first_spread :: proc(residual: ^f64) -> (err: ^f64) {
	err, _ = spread(residual)
	if err != nil {
		fmt.eprintln(err^)
		return
	}
	return
}

trace_pick :: proc(residual: ^f64) -> ^f64 {
	err: ^f64 = pick(residual)
	if err != nil {
		fmt.eprintln(err^)
		return err
	}
	return nil
}

trace_pair :: proc(residual: ^f64) {
	_, err := 1, pick(residual)
	if err != nil {}
}

Probe_Mode :: enum { A, B }

make_probe_mode :: proc() -> Probe_Mode {
	return .A
}

trace_mode_set :: proc() {
	err := bit_set[Probe_Mode]{make_probe_mode(),}
	if err != nil {}
}
