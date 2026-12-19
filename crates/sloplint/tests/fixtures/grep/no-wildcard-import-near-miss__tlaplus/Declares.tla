---- MODULE Declares ----
CONSTANT Key
VARIABLE state
Ready == state = Key
Accept(x) == x = Key
====
