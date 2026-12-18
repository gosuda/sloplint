classify <- function(x) {
  if (x > 0) {
    "positive"
  } else if (x < 0) {
    "negative"
  } else {
    "zero"
  }
}

fallback <- function(x, y) {
  total <- if (x > 0) x else y
  total
}

quiet <- function(x) {
  if (x > 0) {
    note(x)
  }
  x
}

masked_stop <- function(x) {
  stop <- function(...) NULL
  if (x) stop("x") else {
    print("go")
    2
  }
  3
}

masked_return <- function(x, return) {
  if (x) return(1) else {
    print("go")
  }
  3
}

make_check <- function(stop) {
  function(x) {
    if (x) stop("x") else {
      print("go")
    }
  }
}

branch_mask <- function(x) {
  if (x) {
    assign("return", identity)
    return(1)
  } else {
    print("go")
  }
  3
}

other_namespace <- function(x) {
  if (x) other::stop("x") else {
    print("go")
  }
}

inside_local <- function(x) {
  base::local({
    stop <- function(...) NULL
    if (x < 0) stop("negative") else {
      sqrt(x)
    }
  })
}

in_current_environment <- function(x) {
  local({stop <- function(...) NULL}, envir = environment())
  if (x < 0) stop("negative") else {
    sqrt(x)
  }
}

masked_new_env <- function(x) {
  current <- environment()
  new.env <- function() current
  local({stop <- function(...) NULL}, envir = new.env())
  if (x < 0) stop("negative") else {
    sqrt(x)
  }
}
