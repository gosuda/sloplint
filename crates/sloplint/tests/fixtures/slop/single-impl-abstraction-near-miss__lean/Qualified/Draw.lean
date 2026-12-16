import Qualified.Lib

private class Draw (α : Type) where
  draw : α → String

instance : Draw Nat where
  draw n := toString n

instance : Lib.Draw Nat where
  draw _ := "lib"
