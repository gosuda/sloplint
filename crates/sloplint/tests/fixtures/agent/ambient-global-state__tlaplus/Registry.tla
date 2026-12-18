---- MODULE Registry ----
(* --algorithm Lookup {
  variables slots = [i \in BOOLEAN |-> FALSE],
            index = FALSE;
  procedure Reserve(index) {
    Update: with (value = TRUE) {
      index := FALSE || slots[index] := value;
    };
    Back: return;
  }
  { Start: call Reserve(TRUE); }
} *)
====
