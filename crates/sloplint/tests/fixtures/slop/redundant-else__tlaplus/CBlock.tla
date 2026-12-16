---- MODULE CBlock ----
EXTENDS Sequences, TLC
(* --algorithm Review {
variables ready \in BOOLEAN, changed = FALSE;
macro Flip() { changed := ~changed }
procedure Helper() {
  Work: changed := ~changed;
  Back: return;
};
procedure Inspect() {
  Guard: if (ready) {
           return;
         } else {
           Fallback: { changed := TRUE };
         };
  Finish: return;
};
{ Start: call Inspect(); }
} *)
====
