module type Bounds = module type of struct
  let check lower upper =
    let ordered = lower <= upper in
    if not ordered then invalid_arg "lower bound exceeds upper bound"
end
