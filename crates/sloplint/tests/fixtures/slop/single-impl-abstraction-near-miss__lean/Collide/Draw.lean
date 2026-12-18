namespace Old

private class Draw (α : Type) where
  draw : α → String

end Old

namespace New

class Draw (α : Type) where
  draw : α → String

instance : Draw Nat := ⟨toString⟩

end New
