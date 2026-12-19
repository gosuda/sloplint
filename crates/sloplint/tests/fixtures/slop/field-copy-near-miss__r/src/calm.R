to_small <- function(user) {
  list(
    name = user$name,
    email = user$email,
    age = user$age
  )
}

merge_names <- function(first, second) {
  list(
    given = first$given,
    family = second$family,
    nick = first$nick,
    formal = first$formal
  )
}
