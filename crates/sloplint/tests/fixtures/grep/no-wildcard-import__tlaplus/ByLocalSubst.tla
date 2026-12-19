---- MODULE ByLocalSubst ----
VARIABLE current
LOCAL INSTANCE Declares WITH Key <- TRUE, state <- current
Use == Ready /\ Accept(TRUE)
====
