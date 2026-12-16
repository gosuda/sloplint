module collision

open util/ordering[State] as so

sig State {}

pred startsAt[ordering: State] { ordering = so/first }
