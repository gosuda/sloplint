import Lean
open Lean Meta

def loadAll (paths : List System.FilePath) : IO (List String) := do
  try
    paths.mapM IO.FS.readFile
  catch e => do
    IO.println s!"load failed, using no files: {e}"
    pure []

def loadStrict (paths : List System.FilePath) : IO (List String) := do
  try
    paths.mapM IO.FS.readFile
  catch e =>
    throw e

def loadWrapped (paths : List System.FilePath) : IO (List String) := do
  try
    paths.mapM IO.FS.readFile
  catch e => do
    IO.println s!"load failed: {e}"
    throw (IO.userError s!"cannot load {paths.length} files")

def checkDecl (n : Name) : MetaM Unit := do
  try
    discard <| getConstInfo n
  catch ex => do
    logError ex.toMessageData
    throwError "declaration {n} is unavailable"
