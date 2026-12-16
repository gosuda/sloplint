box::use(dplyr[rename])

relabel <- function(df) {
  rename(df, pick = select)
}
