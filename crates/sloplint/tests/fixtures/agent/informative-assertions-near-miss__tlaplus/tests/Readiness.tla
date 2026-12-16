---- MODULE Readiness ----
EXTENDS TLC
IsReady(flag) == flag = TRUE
Checked(flag) == Assert(flag, "Service is not ready")
(* --algorithm Poll
variable ready \in BOOLEAN;
begin
  Validate: assert Assert(ready, "Service is not ready");
            assert (IsReady(ready));
            assert (ready \/ (ready = FALSE));
            assert TRUE;
            await ready;
            print ready;
end algorithm; *)
====
