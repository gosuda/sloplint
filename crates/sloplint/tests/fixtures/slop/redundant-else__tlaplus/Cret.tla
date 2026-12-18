---- MODULE Cret ----
EXTENDS Sequences
(* --algorithm Review {
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect() {
  Guard: if (ready) {
           return;
         } else {
           Fallback: changed := TRUE;
         };
  Finish: return;
};
{ Start: call Inspect(); }
} *)
====
