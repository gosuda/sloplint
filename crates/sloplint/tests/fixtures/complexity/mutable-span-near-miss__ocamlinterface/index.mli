module Index : module type of Hashtbl.Make (struct
  type t = int array
  let equal (a : t) b = a = b
  let hash = fun key ->
    let open Int32 in
    let state = ref 0l in
    state := of_int (Array.length key);
    Array.iter
      (fun value ->
        let word = mul (of_int value) 0xcc9e2d51l in
        let rotated = logor (shift_left word 15) (shift_right_logical word 17) in
        let next = logxor !state (mul rotated 0x1b873593l) in
        let block = logor (shift_left next 13) (shift_right_logical next 19) in
        state := add (mul block 5l) 0xe6546b64l)
      key;
    let length = of_int (4 * Array.length key) in
    let sized = logxor !state length in
    let first = logxor sized (shift_right_logical sized 16) in
    let mixed = mul first 0x85ebca6bl in
    let second = logxor mixed (shift_right_logical mixed 13) in
    let final = mul second 0xc2b2ae35l in
    let digest = logxor final (shift_right_logical final 16) in
    to_int digest land Stdlib.max_int
end)
