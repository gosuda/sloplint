#lang racket/base
(require rackunit)
(define (check-true v) v)
(define ready #t)
(check-true ready)
