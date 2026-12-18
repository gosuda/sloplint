let reconcile_ledger = fun (x : int) -> x

module Ledger = struct
  module Entry = struct type ledger_id = int end
end

let parse_entry (x : int) : int =
  let module Local = struct type entry_id = int end in
  (x : Local.entry_id)

module type Store = sig val get : int end
let packed = (module struct type packed_id = int let get : packed_id = 1 end : Store)
