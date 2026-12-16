package config

import "core:fmt"
import "core:os"

load :: proc(path: string) -> (data: []byte, err: os.Error) {
	data, err = os.read_entire_file_from_path(path, context.allocator)
	if err != nil {
		fmt.eprintln("read failed:", path)
		return nil, err
	}
	return data, nil
}

load_or_empty :: proc(path: string) -> []byte {
	data, err := os.read_entire_file_from_path(path, context.allocator)
	if err != nil {
	}
	return data
}
