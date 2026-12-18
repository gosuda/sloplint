module type Dictionary = module type of Map.Make (struct
  type t = string
  let compare = String.compare
end)
