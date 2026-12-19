package config

import "core:log"
import "core:os"

report :: proc(failure: os.Error) -> os.Error {
	if failure != nil {
		log.error("operation failed")
		return failure
	}
	return nil
}

load_settings :: proc(path: string) -> (data: []byte, err: os.Error) {
	data, err = os.read_entire_file_from_path(path, context.allocator)
	if err != nil {
		log.error("cannot read", path)
		return
	}
	return
}
