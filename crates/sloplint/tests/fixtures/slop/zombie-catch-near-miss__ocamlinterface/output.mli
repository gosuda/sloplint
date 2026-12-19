module type Output = module type of struct
  let write channel text =
    try output_string channel text with Sys_error reason -> prerr_endline reason
end
