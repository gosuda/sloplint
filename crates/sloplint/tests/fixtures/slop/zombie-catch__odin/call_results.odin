#+feature using-stmt
package config

import "core:fmt"
import "core:os"

open_input :: proc(path: string) -> (file: ^os.File, failure: os.Error) {
	return os.open(path)
}

check_input :: proc(path: string) -> os.Error {
	file, open_err := open_input(path)
	if open_err != nil {
		fmt.eprintln(open_err)
		return open_err
	}
	return os.close(file)
}

measure :: proc(value: f64) -> ^f64 {
	return nil
}

measure_with :: proc(measure: proc(value: f64) -> os.Error) {
	err := measure(1)
	if err != nil {}
}

measure_locally :: proc() {
	measure :: proc(value: f64) -> os.Error {
		return nil
	}
	err := measure(2)
	if err != nil {}
}

Probe :: struct {
	measure: proc(value: f64) -> os.Error,
}

measure_probe :: proc(using probe: ^Probe) {
	err := measure(3)
	if err != nil {}
}

inspect :: proc() -> (int, any) {
	return 0, nil
}

inspect_any :: proc() {
	_, err := inspect()
	if err != nil {}
}
