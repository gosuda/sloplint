first_column <- function(df) {
  box::use(dplyr[pick = select])
  pick(df, 1)
}
