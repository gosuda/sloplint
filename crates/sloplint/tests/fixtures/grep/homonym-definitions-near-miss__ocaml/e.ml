let reconcile_batch (x : int) : int =
  let module Batch = struct
    module Entry = struct
      let reconcile_ledger = fun value -> value + 1
    end
  end in
  Batch.Entry.reconcile_ledger x
