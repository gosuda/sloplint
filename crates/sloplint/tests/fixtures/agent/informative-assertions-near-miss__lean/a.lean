#check Nat.add
#eval 1 + 1
#guard_msgs (whitespace := exact) in
  example : (1 : Nat) + 1 = 2 := by rfl

theorem add_comm_one (n : Nat) : n + 1 = 1 + n := by omega
