def renderGreeting (name : String) (loud : Bool) : String :=
  if loud then name else name

def greet (name : String) (loud : Bool) : String :=
  renderGreeting name loud

section
variable (step : Nat → Nat)
def advance (n : Nat) : Nat := step n
end

def step (n : Nat) : Nat := n + 1
def nextCount (n : Nat) : Nat := step n
