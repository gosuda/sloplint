module

public class Draw (α : Type) where
  draw : α → String

public instance : Draw Nat where
  draw n := toString n
