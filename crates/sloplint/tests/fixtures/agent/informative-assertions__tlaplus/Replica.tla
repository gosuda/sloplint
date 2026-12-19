---- MODULE Replica ----
EXTENDS TLC
(* --algorithm Replicate {
  variables live \in BOOLEAN, committed \in BOOLEAN, stale \in BOOLEAN;
  {
    Validate:
      assert ( (* leader *) (live));
      assert (committed = live);
      assert (stale # committed);
  }
} *)
====
