private class Draw (α : Type) where
  draw : α → String

instance : Draw String := ⟨id⟩
