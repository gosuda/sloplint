library("dplyr")

count_rows <- function(df) {
  nrow(df)
}

box::use(dplyr[...])
box :: use(
  ./helpers[fetch, ...]
)
