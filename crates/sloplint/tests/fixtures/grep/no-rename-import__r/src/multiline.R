box::use(
  strings = stringr[
    found = str_detect,
    str_trim
  ]
)

has_word <- function(lines, word) {
  found(str_trim(lines), word)
}
