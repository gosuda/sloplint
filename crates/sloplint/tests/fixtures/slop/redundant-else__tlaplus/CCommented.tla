---- MODULE CCommented ----
EXTENDS Sequences
(* --algorithm Review {
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect() {
  Guard: if (ready) {
           \* leave early
           return;
         } else {
           \* fallback path
           Fallback: changed := TRUE;
         };
  Finish: return;
};
{ Start: call Inspect(); }
} *)
====
