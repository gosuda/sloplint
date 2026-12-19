type config = { path : string }

let load (path : string) : (config, exn) result =
  Ok { path }
