#lang racket/base
(define (grade n)
  (if (>= n 90) 'a
      (if (>= n 80) 'b
          (if (>= n 70) 'c
              (if (>= n 60) 'd
                  (if (>= n 50) 'e 'f))))))
(define table '(if a (if b (if c (if d (if e 1 2) 3) 4) 5) 6))
