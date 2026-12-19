---- MODULE BySubst ----
VARIABLE current
INSTANCE Declares WITH Key <- TRUE, state <- current
Use == Ready /\ Accept(TRUE)
====
