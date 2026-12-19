---- MODULE Lock ----
EXTENDS Naturals
(* --algorithm LockOwner
variables busy = TRUE,
          events = 0;
procedure Release(busy)
variable events = 0;
begin
  Clear: busy := FALSE || events := events + 1;
  Back: return;
end procedure;
begin
  Start: call Release(busy);
  Verify: assert busy;
end algorithm; *)
====
