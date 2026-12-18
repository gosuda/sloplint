---- MODULE Flags ----
Enabled[trace \in BOOLEAN, level \in STRING] == trace \/ (level = "verbose")
LOCAL Capture[trace, verbose \in BOOLEAN] == trace /\ verbose
Observe(trace, verbose) == trace \/ verbose
(* --algorithm Options
procedure Display(trace = FALSE, verbose = TRUE)
begin
  Show: print <<trace, verbose>>;
        return;
end procedure;
begin
  Start: call Display(TRUE, FALSE);
end algorithm; *)
====
