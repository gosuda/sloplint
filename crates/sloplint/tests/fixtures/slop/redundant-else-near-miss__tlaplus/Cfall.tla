---- MODULE Cfall ----
EXTENDS Sequences
(* --algorithm Review {
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect() {
  Guard: if (ready) {
           skip;
         } else {
           Fallback: changed := TRUE;
         };
  Finish: return;
};
{ Start: call Inspect(); }
} *)
====
