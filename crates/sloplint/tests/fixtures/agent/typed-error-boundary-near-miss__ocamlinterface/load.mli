type config = { name : string }

type load_error =
  | Missing_file of string
  | Unreadable of string

val load_config : string -> (config, load_error) result
