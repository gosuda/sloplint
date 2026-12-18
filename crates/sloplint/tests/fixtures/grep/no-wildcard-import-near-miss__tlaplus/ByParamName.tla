---- MODULE ByParamName ----
VARIABLE current
Ops(k) == INSTANCE Declares WITH Key <- k, state <- current
Use == Ops(TRUE)!Ready /\ Ops(TRUE)!Accept(TRUE)
====
