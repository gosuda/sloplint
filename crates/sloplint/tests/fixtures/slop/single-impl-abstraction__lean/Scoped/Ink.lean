namespace Paint.Brush

section Details

private class Ink (α : Type) where
  color : α → String

end Details

instance : Ink String := ⟨id⟩

end Paint.Brush
