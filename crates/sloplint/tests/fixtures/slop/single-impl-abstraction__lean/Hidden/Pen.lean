module

class Pen (α : Type) where
  stroke : α → String

instance : Pen String where
  stroke s := s

public def sign (s : String) : String :=
  Pen.stroke s
