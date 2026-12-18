package probe

import "core:fmt"
import "core:os"
import "core:strings"

load :: proc(path: string) -> ([]byte, os.Error) {
	data, err := os.read_entire_file_from_path(path, context.allocator)
	if err != nil {
		return nil, err
	}
	return data, nil
}

readable :: proc(path: string) -> bool {
	data, err := load(path)
	if err != nil {
		fmt.eprintln("read failed:", path)
		return err == nil
	}
	delete(data)
	return true
}

load_or_skip :: proc(path: string) -> []byte {
	data, err := load(path)
	if err != nil {
	} else {
		return data
	}
	return nil
}

discard :: proc(path: string) {
	defer {
		err := os.remove(path)
		if err != nil {}
	}
}

export_name :: proc(name: string) -> cstring {
	text := strings.clone_to_cstring(name)
	if text != nil {
		fmt.eprintln("exported", name)
		return text
	}
	return nil
}

Read_Error :: struct { code: int }

clear :: proc(err: ^Read_Error) {
	if err != nil {}
}
