summarize <- function(x) {
  UseMethod("summarize")
}

summarize.default <- function(x) {
  x
}
