def combine (xs : List Nat) (x y : Nat) : Nat := xs.length + x + y

def total : Nat :=
  combine [ 1,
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
    13,
    14,
    15,
    16 ] (Nat.succ 1) 3

def short : Nat := combine [1] 2 3
