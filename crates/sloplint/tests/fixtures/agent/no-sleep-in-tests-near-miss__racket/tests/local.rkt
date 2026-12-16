#lang racket/base
(define (sleep n) n)
(module+ test
  (sleep 5)
  '(sleep 1))
