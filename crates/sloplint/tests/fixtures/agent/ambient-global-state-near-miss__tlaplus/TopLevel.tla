---- MODULE TopLevel ----
(* --algorithm LockOwner
variable busy = TRUE;
procedure Observe()
begin
  Read: assert busy;
  Back: return;
end procedure;
begin
  Start: call Observe();
  Clear: busy := FALSE;
end algorithm; *)
====
