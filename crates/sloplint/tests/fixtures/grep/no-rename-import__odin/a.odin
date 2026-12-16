package probe

import sc "core:strconv"
import rl "vendor:raylib"

window_id :: proc(label: string) -> (int, bool) {
	if !rl.IsWindowReady() {
		return 0, false
	}
	return sc.parse_int(label)
}
