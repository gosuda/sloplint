namespace Spaced

private class Shape (α : Type) where
  sides : α → Nat

end Spaced

instance : Spaced.Shape Nat where
  sides n := n
