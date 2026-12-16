---- MODULE Flags ----
Enabled[trace \in BOOLEAN, verbose \in BOOLEAN] == trace \/ verbose
Capture[trace, verbose \in BOOLEAN] == trace /\ verbose
====
