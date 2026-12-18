import 'dart:core';
import 'dart:core' as sdk;

dynamic makeSymbol(dynamic name) {
  return Symbol(name);
}

sdk.Symbol makePrefixed(String name) => sdk.Symbol.new(name);
