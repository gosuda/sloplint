def announce (cancelled : Bool) : IO Unit := do
  if cancelled then return () else IO.println "active"
  IO.println "done"

def sendReport (offline muted : Bool) : IO Unit := do
  if offline then return ()
  if muted then return () else IO.println "sending"
  IO.println "sent"
