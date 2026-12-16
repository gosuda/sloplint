module tour/weave

open util/ordering[State] as ord
open util/integer
open util/ternary
open util/sequence
open util/relation
open util/graph
open util/path
open util/natural
open lib/address
open lib/calendar
open lib/permission
open lib/hierarchy
open lib/versioning
open lib/locking
open lib/audit
open lib/limits

sig State {}

pred init[s: State] {
  no s
}
