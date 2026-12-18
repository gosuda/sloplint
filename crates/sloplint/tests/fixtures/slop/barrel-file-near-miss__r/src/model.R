#' @export
fit_model <- function(data) stats::lm(y ~ x, data = data)
