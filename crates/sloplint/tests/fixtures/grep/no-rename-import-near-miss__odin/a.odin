package probe

import "core:fmt"
import "core:hash"
import ch "core:crypto/hash"
import strings "core:strings"
foreign import libc "system:c"

foreign libc {
	puts :: proc(s: cstring) -> i32 ---
}

digest :: proc(label: string) {
	data := transmute([]byte)strings.trim_space(label)
	fmt.println(hash.crc32(data), ch.hash_bytes(.SHA256, data))
}
