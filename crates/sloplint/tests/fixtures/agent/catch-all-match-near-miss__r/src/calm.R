describe_mode <- function(mode) {
  switch(mode,
    fast = "runs fast",
    slow = "runs slow",
    "unknown mode"
  )
}
