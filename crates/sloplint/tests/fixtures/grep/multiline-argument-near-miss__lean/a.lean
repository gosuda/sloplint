def total (xs : List Nat) : Nat :=
  List.sum [ 1, 2, 3, 4, 5,
    6, 7, 8, 9, 10 ]

def weights : List Nat :=
  [ 1, 2, 3, 4, 5, 6, 7, 8 ]

def part : Nat := List.sum weights
