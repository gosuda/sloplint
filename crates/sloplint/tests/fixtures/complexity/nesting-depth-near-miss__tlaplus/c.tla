---- MODULE DepthMixed ----
Mixed(S) ==
    \A x \in S :
        IF x > 0 THEN
            \E y \in S : y = x
        ELSE FALSE
====
