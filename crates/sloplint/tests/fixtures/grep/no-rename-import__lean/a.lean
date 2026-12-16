open Nat renaming succ → s
open scoped Nat

def twice (n : Nat) : Nat := s (s n)
