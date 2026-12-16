module sequence

open util/ordering[State] as clock

sig State {}

pred initial[s: State] { s = clock/first }
