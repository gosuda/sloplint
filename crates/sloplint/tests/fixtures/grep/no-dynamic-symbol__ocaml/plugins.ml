let load_plugin dir name = Dynlink.loadfile (Filename.concat dir (name ^ ".cmxs"))
let load_private path = Dynlink.loadfile_private path
let load_checked path = (Dynlink.loadfile : string -> unit) path
module D = Dynlink
let load_alias path = D.loadfile path
let load_local path = Dynlink.(loadfile path)
let load_scoped path = let open Dynlink in loadfile_private path
let load_module path = let module L = Dynlink in L.loadfile path
let load_bound path = let loadfile = Dynlink.loadfile in loadfile path
let load_adapted name = Dynlink.loadfile (Dynlink.adapt_filename (name ^ ".cmo"))
let load_piped dir name = Filename.concat dir name |> Dynlink.loadfile
let load_applied path = Dynlink.loadfile_private @@ String.trim path
let load_all paths = List.iter Dynlink.loadfile paths
let load_mapped paths = List.map Dynlink.loadfile paths
let load_all_private paths = List.iter Dynlink.loadfile_private paths
let load_mixed path =
  List.map
    (D.loadfile_private : string -> unit)
    ["plugins/core.cmxs"; path]
