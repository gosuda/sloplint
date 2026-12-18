private class Draw (α : Type) where
  draw : α → String

instance : Draw Nat where
  draw n := toString n

def Meters := Nat
deriving Draw
