module timeline

open util/ordering[State] as so

sig State {}

pred startsAt[s: State] { s = so/first }
