---- MODULE Outside ----
EXTENDS Sequences
(* --algorithm Review
variables ready \in BOOLEAN, changed = FALSE;
begin
  Guard: if ready then
           return;
         else
           Fallback: changed := TRUE;
         end if;
end algorithm; *)
====
