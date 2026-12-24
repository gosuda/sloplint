func load(entries: [String: String], key: String) -> String? {
    return entries[key]
}

func notImplemented(_ what: String) -> String {
    return "\(what) is not implemented"
}

func remove(key: String) {
    fatalError("cannot remove \(key) from a read-only cache")
}
