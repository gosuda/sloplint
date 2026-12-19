import Lean
open Lean

unsafe def lookupMain : CoreM (IO Unit) :=
  evalConst (IO Unit) `handler_main

unsafe def knownType (ty : Name) : CoreM (IO Unit) :=
  Lean.evalConstCheck (IO Unit) ty `handler_main

unsafe def knownValue (env : Environment) (opts : Options) : Except String Nat :=
  Environment.evalConst Nat env opts `count false

unsafe def namedMain : CoreM (IO Unit) :=
  evalConst (IO Unit) (constName := `handler_main)

def localCall (evalConst : Type → Name → Nat) (key : String) : Nat :=
  evalConst (IO Unit) (Name.mkSimple s!"handler_{key}")
