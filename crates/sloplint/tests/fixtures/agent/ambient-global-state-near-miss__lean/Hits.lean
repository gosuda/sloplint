initialize hitCount : IO.Ref Nat ← IO.mkRef 0

def readOnly : IO Nat := hitCount.get

def updateParam (hitCount : IO.Ref Nat) : IO Unit := do
  let _ ← IO.getEnv "COUNTER"
  hitCount.modify (· + 1)

def capture (hitCount : IO.Ref Nat) : IO Unit := do
  let update : Nat → IO Unit := fun n => hitCount.set n
  update 1

def localRef : IO Unit := do
  let hitCount ← IO.mkRef 0
  let _ ← IO.getEnv "COUNTER"
  hitCount.set 2

def nested (r : IO.Ref Nat) : IO Unit := let hitCount := r; hitCount.set 3

def many (refs : List (IO.Ref Nat)) : IO Unit := do
  for hitCount in refs do
    hitCount.set 4

def byPattern (ref : Option (IO.Ref Nat)) : IO Unit :=
  match ref with
  | some hitCount => hitCount.set 5
  | none => pure ()

def tupleRef (refs : IO.Ref Nat × Nat) : IO Unit := do
  let (hitCount, n) := refs
  hitCount.set n
