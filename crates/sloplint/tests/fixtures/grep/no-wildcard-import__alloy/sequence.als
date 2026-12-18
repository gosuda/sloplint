module sequence

open util/ordering[State]

sig State {}

pred initial[s: State] { s = first }
