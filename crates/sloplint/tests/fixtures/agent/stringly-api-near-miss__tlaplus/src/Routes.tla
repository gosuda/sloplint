---- MODULE Routes ----
Route[origin \in STRING, via \in BOOLEAN, destination \in STRING] == <<origin, via, destination>>
Leg[origin \in STRING, <<a, b>> \in STRING \X STRING, via, destination \in STRING] ==
    <<origin, a, b, via, destination>>
Unbounded(origin, via, destination) == <<origin, via, destination>>
====
