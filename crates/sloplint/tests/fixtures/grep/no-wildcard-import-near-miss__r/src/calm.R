requireNamespace("dplyr")
source("helpers.R")

count_rows <- function(df) {
  nrow(df)
}

box::use(dplyr[select, filter])
box::use(utils)
other::use(pkg[...])
selected <- dplyr::select(df, 1)
quote(box::use(dplyr[...]))
local_import <- function() box::use(stats[...])
