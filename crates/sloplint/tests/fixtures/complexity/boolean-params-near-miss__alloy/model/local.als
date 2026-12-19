module local
open util/boolean as B

abstract sig Bool {}
one sig Yes, No extends this/Bool {}

pred assign[a, b: this/Bool] {
  a in Yes implies b in No
}
