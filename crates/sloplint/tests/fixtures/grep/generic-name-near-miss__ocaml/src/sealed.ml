module Counting = (struct
  module Steps = struct
    let rec process n = if n <= 0 then 0 else handle (n - 1)
    and handle n = if n <= 0 then 1 else process (n - 1)
  end
end : sig end)

let count n =
  let module Local : sig
    val process : int -> int
  end = struct
    let process n = n
  end in
  Local.process n
