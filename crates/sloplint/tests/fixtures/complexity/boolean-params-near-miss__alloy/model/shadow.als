module shadow
open util/boolean

sig Job {}

pred pick[Bool: set Job, first, second: Bool] {
  first + second in Bool
}
