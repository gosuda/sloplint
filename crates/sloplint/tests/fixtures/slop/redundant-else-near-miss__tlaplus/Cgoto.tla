---- MODULE Cgoto ----
EXTENDS Sequences
(* --algorithm Review {
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect() {
  Guard: if (ready) {
           goto Finish;
         } else {
           Fallback: changed := TRUE;
         };
  Finish: return;
};
{ Start: call Inspect(); }
} *)
====
