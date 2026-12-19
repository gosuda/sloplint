module timeline

open util/ordering[State] as so
open util/ordering[Event] as eo

sig State {}
sig Event {}

pred startsAt[s: State, e: Event] { s = so/first and e = eo/first }
