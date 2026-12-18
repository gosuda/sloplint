---- MODULE Workers ----
EXTENDS Naturals

(* --algorithm Workers
variables done = 0;

process Worker \in 1..2
variables count = 0;
begin
  w01: count := count + 1;
  w02: skip;
  w03: skip;
  w04: skip;
  w05: skip;
  w06: skip;
  w07: skip;
  w08: skip;
  w09: skip;
  w10: skip;
  w11: skip;
  w12: skip;
  w13: skip;
  w14: skip;
  w15: skip;
  w16: count := count + self;
  w17: done := done + count;
end process;
end algorithm *)
====
