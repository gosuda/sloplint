val manage : int -> unit
val run : int -> unit
module type Decoder = sig
  val parse_data : bytes -> int
  val parse_header : bytes -> int
end
module Packet : sig
  val getData : (unit -> bytes)
  val get_header : unit -> bytes
end
