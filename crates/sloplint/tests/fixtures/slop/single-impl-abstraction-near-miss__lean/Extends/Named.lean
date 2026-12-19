private class Named (α : Type) where
  name : α → String

class Labeled (α : Type) extends Named α where
  label : α → String

instance : Named Int := ⟨fun _ => "int"⟩

instance : Labeled Nat where
  name _ := "nat"
  label _ := "n"
