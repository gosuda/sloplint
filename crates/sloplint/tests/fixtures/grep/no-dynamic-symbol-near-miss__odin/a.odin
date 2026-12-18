package probe

import "core:reflect"

lookup_field :: proc(t: reflect.Type_Info) -> rawptr {
    return reflect.struct_field_by_name(t, "name")
}

Registry :: struct {
    struct_field_by_name: proc(info: reflect.Type_Info, label: string) -> rawptr,
}

resolve_field :: proc(registry: Registry, info: reflect.Type_Info, stem: string) -> rawptr {
    return registry.struct_field_by_name(info, stem + "_member")
}
