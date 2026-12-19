#' @export
box::use(./forward[fit_model])
fit_clean <- function(data) fit_model(stats::na.omit(data))
