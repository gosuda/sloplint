module type Dictionary = module type of Map.Make (struct
  type t = string
  let compare = fun a b -> String.compare a b
end)
