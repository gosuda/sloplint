library("dplyr")

count_distinct <- function(df) {
  dplyr::n_distinct(df$id)
}
