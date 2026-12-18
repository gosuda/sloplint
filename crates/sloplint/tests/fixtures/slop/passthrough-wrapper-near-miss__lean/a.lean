def renderGreeting (name : String) : String :=
  name

def greet (name : String) : String :=
  "hi " ++ renderGreeting name

section
variable (step : Nat → Nat)
def advance (value : Nat) : Nat := step value
end

variable (nextStep : Nat → Nat) in
def advanceOnce (value : Nat) : Nat := nextStep value

section
variable («f.run» : Nat → Nat)
def route (n : Nat) : Nat := «f.run» n
end
