---- MODULE WrapNear ----
EXTENDS Naturals
Target(a, b) == a + b
Half(a, b) == Target(a, 0)
Bump(a, b) == Target(a, b) + 1
Swap(a, b) == Target(b, a)
Const == Target(1, 2)
====
