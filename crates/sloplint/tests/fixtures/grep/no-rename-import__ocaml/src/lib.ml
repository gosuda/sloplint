module J = Yojson
module S = String

let parse (s : string) : string =
  J.to_string s

let shout (s : string) : string =
  S.uppercase_ascii s
