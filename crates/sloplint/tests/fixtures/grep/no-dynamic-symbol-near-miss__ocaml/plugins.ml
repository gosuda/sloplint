let load_core () = Dynlink.loadfile "plugins/core.cmxs"
let load_joined () = Dynlink.loadfile_private ("plugins/" ^ {|private.cmxs|})
let load_portable () = Dynlink.loadfile (Dynlink.adapt_filename "plugins/core.cmo")
let load_piped () = "plugins/core.cmo" |> Dynlink.adapt_filename |> Dynlink.loadfile
let adapt path = Dynlink.adapt_filename path

module type Contract = module type of struct
  let load path = Dynlink.loadfile path
end

module type Loader = sig val loadfile : string -> bool end
module Files = struct let loadfile = Sys.file_exists end
let exists path = Files.loadfile path
let local path = let module Dynlink = Files in Dynlink.loadfile path
let unpack (module Dynlink : Loader) path = Dynlink.loadfile path
module Make (Dynlink : Loader) = struct
  let read path = Dynlink.loadfile path
end
let reopened path = Files.(loadfile path)
let rebound path = let open Dynlink in let loadfile = Sys.file_exists in loadfile path
let parameter loadfile path = loadfile path
let piped path = path |> Files.loadfile
let load_literals () =
  List.iter Dynlink.loadfile ["core.cma"; (* portable *) Dynlink.adapt_filename "db.cma"]
let load_cons () = List.map Dynlink.loadfile_private ("core.cma" :: [])
let empty () = List.iter Dynlink.loadfile []
let deferred () = List.map Dynlink.loadfile
let unused () = ignore Dynlink.loadfile
let discarded paths = (fun _ data -> data) Dynlink.loadfile paths
let local_list paths =
  let module List = struct let iter _ _ = () end in
  List.iter Dynlink.loadfile paths
let local_loader paths =
  let module Dynlink = Files in
  List.map Dynlink.loadfile paths
module type Mapper = sig val map : (string -> unit) -> string list -> unit list end
let packed (module List : Mapper) paths = List.map Dynlink.loadfile paths
module Dynlink = Files
let read path = Dynlink.loadfile path
let check_all paths = List.map Dynlink.loadfile paths
