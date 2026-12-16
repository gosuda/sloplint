module Store {
  export provides Box, Box.Read
  trait Reader { method Read() returns (value: int) }
  class Box extends Reader {
    method Read() returns (value: int) { value := 1; }
  }
}

module Top {
  module Nested {
    export provides Point
    trait Reader {}
    class Point extends Reader {}
  }
}
