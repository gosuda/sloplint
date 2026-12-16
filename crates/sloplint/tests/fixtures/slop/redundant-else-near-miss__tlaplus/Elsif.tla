---- MODULE Elsif ----
EXTENDS Sequences
(* --algorithm Review
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect()
begin
  Guard: if ready then
           return;
         elsif changed then
           skip;
         else
           Fallback: changed := TRUE;
         end if;
  Finish: return;
end procedure;
begin
  Start: call Inspect();
end algorithm; *)
====
