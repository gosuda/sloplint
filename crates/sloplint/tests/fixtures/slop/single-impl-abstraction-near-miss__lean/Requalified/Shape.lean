namespace Geo

private class Shape (α : Type) where
  sides : α → Nat

instance : Shape Nat := ⟨id⟩

end Geo

instance : Geo.Shape Int := ⟨fun _ => 0⟩
