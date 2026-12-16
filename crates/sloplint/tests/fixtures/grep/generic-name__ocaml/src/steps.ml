module Counting : sig
  module Steps : sig
    val process : int -> int
  end
end = struct
  module Steps = struct
    let rec process n = if n <= 0 then 0 else count_down (n - 1)
    and count_down n = if n <= 0 then 1 else process (n - 1)
  end
end
