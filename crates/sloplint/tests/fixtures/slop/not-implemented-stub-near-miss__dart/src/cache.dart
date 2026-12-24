String? load(Map<String, String> entries, String key) {
  return entries[key];
}

StateError notImplemented(String what) {
  return StateError('$what is not implemented');
}

void remove(String key) {
  throw UnsupportedError('cannot remove $key');
}
