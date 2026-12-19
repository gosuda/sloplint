val manage : int
module type Decoder = sig
  val parse_data : (bytes -> int) option
end
module Packet : sig
  val getData : int * (unit -> bytes)
end
