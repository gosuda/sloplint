private class Draw (α : Type) where
  draw : α → String

structure Circle where
  radius : Nat

instance : Draw Circle where
  draw c := toString c.radius

def render (c : Circle) : String :=
  Draw.draw c
