open Dynlink

let rec loadfile path = path = "" || loadfile (Filename.dirname path)
let exists path = loadfile path
