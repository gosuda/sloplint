module receiver
open util/boolean

fun Bool.both[other: Bool]: Bool {
  this + other in True implies True else False
}
