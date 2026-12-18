---- MODULE Registry ----
(* --algorithm Lookup {
  variables slots = [i \in BOOLEAN |-> FALSE],
            index = FALSE;
  procedure Reserve(index) variable slots
  {
    Update: slots := [i \in BOOLEAN |-> index];
    Back: return;
  }
  { Start: call Reserve(TRUE); }
} *)
====
