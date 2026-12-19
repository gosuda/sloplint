module type Request = module type of struct
  let submit cancelled =
    (if cancelled then failwith "cancelled"
     else print_endline "active");
    print_endline "done"
end
