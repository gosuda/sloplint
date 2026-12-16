import Qualified.Lib

private class Draw (α : Type) where
  draw : α → String

namespace Lib

instance : Draw Nat where
  draw n := toString n

end Lib

example : Lib.Draw Nat := inferInstance
