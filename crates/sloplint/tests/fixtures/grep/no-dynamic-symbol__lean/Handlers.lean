import Lean
open Lean

unsafe def lookupHandler (key : String) : CoreM (IO Unit) :=
  evalConst (IO Unit) (Name.mkSimple s!"handler_{key}")

unsafe def loadAction (symbol : Name) : CoreM (IO Unit) :=
  Lean.evalConstCheck (IO Unit) `IO symbol

unsafe def loadValue (env : Environment) (opts : Options) (symbol : Name) : Except String Nat :=
  Environment.evalConst Nat env opts symbol false

unsafe def loadUnchecked (symbol : Name) : CoreM (IO Unit) :=
  evalConst (IO Unit) symbol (checkMeta := false)
