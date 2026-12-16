private class Area (α : Type) where
  area : α → Nat

structure Square where
  side : Nat

instance instAreaSquare : Area Square := ⟨fun s => s.side * s.side⟩

def total (s : Square) : Nat :=
  Area.area s
