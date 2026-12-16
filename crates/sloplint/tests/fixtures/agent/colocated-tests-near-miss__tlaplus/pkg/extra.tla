---- MODULE RedColocExtra ----
EXTENDS Naturals
Init == x = 0
Next == x' = x + 1
Double(n) == 2 * n
Triple(n) == 3 * n
Spec == Init /\ [][Next]_x
====
