---- MODULE CBranches ----
EXTENDS Sequences
(* --algorithm Review {
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect() {
  Guard: if (ready) {
           if (changed) {
             return;
           } else {
             Inner: changed := TRUE;
           };
         } else {
           Outer: changed := FALSE;
         };
  Later: if (changed) {
           return;
         } else {
           skip;
           Delayed: changed := TRUE;
         };
  Chain: if (ready) {
           return;
         } else if (changed) {
           return;
         } else {
           Fallback: changed := TRUE;
         };
  Finish: return;
};
{ Start: call Inspect(); }
} *)
====
