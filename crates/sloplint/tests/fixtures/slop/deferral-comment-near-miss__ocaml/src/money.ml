let round amount =
  (* Keep the existing rounding *)
  (* for now because older clients require it. *)
  Float.round amount

let truncate amount =
  (* For now, drop the fraction. See [#482]. *)
  Float.trunc amount
