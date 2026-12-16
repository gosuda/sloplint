box::use(dplyr[pick = select])

first_column <- function(df) {
  pick(df, 1)
}
