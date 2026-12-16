---- MODULE ByNamedSubst ----
VARIABLE current
Ops == INSTANCE Declares WITH Key <- TRUE, state <- current
Use == Ops!Ready /\ Ops!Accept(TRUE)
====
