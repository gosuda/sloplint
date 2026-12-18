---- MODULE Selection ----
ContainsOne(items) == 1 \in items
Chosen == ContainsOne({
  1,
  2,
  3,
  4,
  5,
  6,
  7,
  8,
  9,
  10,
  11,
  12
})
SeqOps == INSTANCE Sequences
Count == SeqOps!Len(<<
  1,
  2,
  3,
  4,
  5,
  6,
  7,
  8,
  9,
  10,
  11,
  12
>>)
HasLabel(row) == row.label # ""
Tagged == HasLabel([
  label |-> "sync",
  title |-> "refresh",
  owner |-> "ops",
  region |-> "east",
  tenant |-> "retail",
  priority |-> 1,
  state |-> "ready",
  project |-> "orders",
  group |-> "data",
  phase |-> 2,
  queue |-> "slow",
  origin |-> "api"
])
(* --algorithm Choose
variable selected = ContainsOne({
  1,
  2,
  3,
  4,
  5,
  6,
  7,
  8,
  9,
  10,
  11,
  12,
  13
});
begin
  Report: print selected;
end algorithm; *)
====
