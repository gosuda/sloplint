#lang racket/base
(define (band n)
  (if (>= n 1)
      (if (>= n 2)
          (if (>= n 3)
              (if (>= n 4)
                  (if (>= n 5)
                      5
                      4)
                  3)
              2)
          1)
      0))
