check_sign <- function(x) {
  if (x > 0) {
    return(x)
  } else {
    -x
  }
}

guard <- function(x) {
  if (x < 0) stop("negative") else {
    x <- sqrt(x)
  }
  stop <- function(value) value
  stop(x)
}

qualified <- function(x, stop, return) {
  if (x < 0) base::stop("negative") else {
    x <- sqrt(x)
  }
  if (x == 0) base::return(0) else {
    log(x)
  }
}

non_function <- function(x) {
  stop <- 0
  if (x < stop) stop("negative") else {
    sqrt(x)
  }
}

early_return <- function(x) {
  if (x) {
    return(1)
    print(2)
  } else {
    0
  }
}

after_base_local <- function(x) {
  base::local({stop <- function(...) NULL})
  if (x < 0) stop("negative") else {
    sqrt(x)
  }
}

after_local <- function(x) {
  local({stop <- function(...) NULL})
  if (x < 0) stop("negative") else {
    sqrt(x)
  }
}

after_fresh_local <- function(x) {
  local({stop <- function(...) NULL}, envir = new.env())
  if (x < 0) stop("negative") else {
    sqrt(x)
  }
}

after_named_base_local <- function(x) {
  base::local(envir = base::new.env(), expr = {stop <- function(...) NULL})
  if (x < 0) stop("negative") else {
    sqrt(x)
  }
}
