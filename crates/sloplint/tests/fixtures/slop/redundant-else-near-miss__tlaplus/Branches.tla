---- MODULE Branches ----
EXTENDS Sequences
(* --algorithm Review
variables ready \in BOOLEAN, changed = FALSE;
procedure Inspect()
begin
  Guard: if ready then
           if changed then
             return;
           else
             Inner: changed := TRUE;
           end if;
         else
           Outer: changed := FALSE;
         end if;
  Choice: either
            return;
          or
            Fallback: changed := TRUE;
          end either;
  Finish: return;
end procedure;
begin
  Start: call Inspect();
end algorithm; *)
====
