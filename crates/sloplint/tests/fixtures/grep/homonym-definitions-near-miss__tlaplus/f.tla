---- MODULE RedHomF ----
Init == v = 0
Next == v' = v + 1
Spec == Init /\ [][Next]_v
====
