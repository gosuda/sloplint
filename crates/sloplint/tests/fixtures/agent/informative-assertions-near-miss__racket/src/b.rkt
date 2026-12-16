#lang racket/base
(require rackunit)

(define (valid? n) (positive? n))
(define ready (valid? 3))

(check-true ready "quota must stay positive")
