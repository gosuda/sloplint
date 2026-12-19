type priority = Urgent | Normal | Deferred

module Queue : module type of Set.Make (struct
  type t = priority
  let rank p = match p with Urgent -> 0 | Normal -> 1 | Deferred -> 2
  let compare a b = Int.compare (rank a) (rank b)
end)
