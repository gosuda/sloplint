type config = { name : string }

val load_config : string -> (config, exn) result
