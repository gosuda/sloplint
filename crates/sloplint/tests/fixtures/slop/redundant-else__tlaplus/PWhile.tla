---- MODULE PWhile ----
EXTENDS Sequences, TLC
(* --algorithm Review
variables ready \in BOOLEAN, changed = FALSE;
macro Flip() begin changed := ~changed; end macro;
procedure Helper()
begin
  Work: changed := ~changed;
  Back: return;
end procedure;
procedure Inspect()
begin
  Guard: if ready then
           return;
         else
           Fallback: while changed do changed := FALSE; end while;
         end if;
  Finish: return;
end procedure;
begin
  Start: call Inspect();
end algorithm; *)
====
