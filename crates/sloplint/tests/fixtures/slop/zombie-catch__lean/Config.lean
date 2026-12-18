import Lean
open Lean Meta

def loadAll (paths : List System.FilePath) : IO (List String) := do
  try
    paths.mapM IO.FS.readFile
  catch e => do
    IO.println s!"load failed: {e}"
    throw e

def checkDecl (n : Name) : MetaM Unit := do
  try
    discard <| getConstInfo n
  catch ex => do
    logError ex.toMessageData
    throw ex
