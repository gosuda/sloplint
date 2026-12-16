type config = { path : string }

type load_error =
  | Missing_file
  | Invalid_contents

let load (path : string) : (config, load_error) result =
  Ok { path }
