dynamic fixedSymbol() {
  return Symbol('name');
}

String localKey(String name) {
  String Symbol(String value) => value;
  return Symbol(name);
}

dynamic captured(dynamic Symbol) {
  dynamic read(String name) => Symbol(name);
  return read;
}
