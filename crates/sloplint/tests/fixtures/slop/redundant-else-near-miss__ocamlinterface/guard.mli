module type Request = module type of struct
  let submit cancelled =
    (if cancelled then print_endline "cancelled"
     else print_endline "active");
    print_endline "done"
end
