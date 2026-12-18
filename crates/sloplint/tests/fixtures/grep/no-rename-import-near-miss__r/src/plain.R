box::use(dplyr[select], ./helpers[clean_rows])

first_column <- function(df) {
  select(clean_rows(df), 1)
}
