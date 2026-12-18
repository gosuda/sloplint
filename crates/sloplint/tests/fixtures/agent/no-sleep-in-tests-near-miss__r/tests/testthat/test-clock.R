test_that("another package owns the clock", {
  fakeclock::Sys.sleep(1)
  clock$Sys.sleep(1)
})
