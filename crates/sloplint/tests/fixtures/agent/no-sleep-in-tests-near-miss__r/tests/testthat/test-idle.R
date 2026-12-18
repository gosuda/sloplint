test_that("zero delays do not wait for the clock", {
  Sys.sleep(0)
  Sys.sleep(time = 0L)
  base::Sys.sleep((0.0e3))
  Sys.sleep(-0)
  Sys.sleep(0x0)
})
