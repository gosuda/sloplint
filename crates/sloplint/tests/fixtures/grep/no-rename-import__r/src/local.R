box::use(./helpers[tidy = clean_rows])

count_rows <- function(rows) {
  length(tidy(rows))
}
