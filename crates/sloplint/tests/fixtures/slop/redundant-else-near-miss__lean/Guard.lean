def announce (cancelled : Bool) : IO Unit := do
  if cancelled then IO.println "cancelled" else IO.println "active"
  IO.println "done"

def tailAction (stop : Bool) : IO Unit := do
  if stop then return () else IO.println "active"

def value (stop : Bool) : IO Nat := do
  let action : IO Nat := if stop then pure 0 else pure 1
  action

def hypothesis (n : Nat) : IO Unit := do
  if h : n = 0 then return () else IO.println n
  IO.println "done"

def chain (stop retry : Bool) : IO Unit := do
  if stop then return () else if retry then return () else IO.println "active"
  IO.println "done"
