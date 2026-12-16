module Shared {
  export provides Box
  trait Reader {}
  class Box extends Reader {}
  class Cache extends Reader {}
}

module Open {
  export provides Box, Reader
  trait Reader {}
  class Box extends Reader {}
}

module Family {
  export provides Box
  trait Reader {}
  trait Derived extends Reader {}
  class Box extends Reader {}
  class Cache extends Derived {}
}
