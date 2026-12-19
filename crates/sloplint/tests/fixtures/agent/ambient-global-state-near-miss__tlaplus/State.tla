---- MODULE State ----
VARIABLE busy
Init == busy = TRUE
Release == busy /\ busy' = FALSE
Spec == Init /\ [][Release]_busy
====
