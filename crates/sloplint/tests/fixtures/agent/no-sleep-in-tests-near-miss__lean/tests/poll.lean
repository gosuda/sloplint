def main : IO Unit := do
  let started ← IO.monoMsNow
  IO.println s!"started at {started}"

def yieldNow : IO Unit := do
  IO.sleep 0
  IO.sleep (0 : UInt32)
  IO.sleep 0x0
  IO.sleep (ms := 0)

def OtherIO.sleep (_delay : UInt32) : IO Unit := pure ()

def simulated (sleep : UInt32 → IO Unit) : IO Unit := do
  sleep 4
  OtherIO.sleep 10

structure Clock where
  sleep : UInt32 → IO Unit

def simulatedClock (IO : Clock) : _root_.IO Unit := do
  IO.sleep 10

def localClock (clock : Clock) : IO Unit := do
  let IO := clock
  IO.sleep 10

def scopedClock (clock : Clock) : IO Unit := let IO := clock; IO.sleep 4
