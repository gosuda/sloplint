type ('a,'b) result = R of 'a * 'b
let f (_ : int) : (unit, exn) Stdlib.result = Ok ()
