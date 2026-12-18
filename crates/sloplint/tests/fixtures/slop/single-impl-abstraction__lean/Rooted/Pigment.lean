namespace Paint

private class Pigment (α : Type) where
  color : α → String

end Paint

namespace Brush

instance : _root_.Paint.Pigment String := ⟨id⟩

end Brush
