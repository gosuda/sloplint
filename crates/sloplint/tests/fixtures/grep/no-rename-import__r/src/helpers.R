#' @export
clean_rows <- function(rows) {
  rows[!is.na(rows)]
}
