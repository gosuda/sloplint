box::use(dp = dplyr)

first_column <- function(df) {
  dp$select(df, 1)
}
