module type Diagnostic = module type of struct
  let warn path = prerr_endline path
end
