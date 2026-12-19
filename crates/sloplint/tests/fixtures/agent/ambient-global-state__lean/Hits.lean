initialize hitCount : IO.Ref Nat ← IO.mkRef 0

def recordHit : IO Nat := do
  hitCount.modify (· + 1)
  hitCount.get

initialize retries : IO.Ref Nat ← IO.mkRef 0

def retryBudget : IO Nat := do
  let raw ← IO.getEnv "MAX_RETRIES"
  retries.set ((raw.bind String.toNat?).getD 3)
  retries.get
