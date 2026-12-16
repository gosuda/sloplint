def main : IO Unit := do
  IO.sleep 500

def poll : IO Unit := do
  IO.sleep 10

def waitForResult (delay : UInt32) : IO Unit := do
  IO.sleep delay
  _root_.IO.sleep 1
  (IO.sleep) 5
  IO.sleep (ms := 0xB)

structure TestClock where
  sleep : UInt32 → IO Unit

def waitWithClock (clock : Option TestClock) : IO Unit := do
  let some IO := clock | IO.sleep 7
  IO.sleep 7

def waitAfterCheck (clock : Option TestClock) : IO Unit := do
  if let some IO := clock then IO.sleep 7
  IO.sleep 7

def waitWithLocalClock (clock : TestClock) : IO Unit := do
  let IO := clock; IO.sleep 1
  IO.sleep 2
  _root_.IO.sleep 3

def waitWithFallback (clock : Option TestClock) : IO Unit := do
  if let some IO := clock then IO.sleep 1 else
    IO.sleep 2
  IO.sleep 3
