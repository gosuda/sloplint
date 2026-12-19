Sys.sleep <- function(time) invisible(time)
test_that("explicit base lookup bypasses the local clock", {
  Sys.sleep(1)
  base::Sys.sleep(time = getOption("retry.delay", 1))
})
