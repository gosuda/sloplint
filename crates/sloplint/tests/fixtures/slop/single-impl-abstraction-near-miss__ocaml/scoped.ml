module Inner = struct
  module type T = sig val y : string end
end
let f () =
  let module type T = sig val x : int end in
  let open Inner in
  let module M : T = struct let y = "s" end in
  M.y
