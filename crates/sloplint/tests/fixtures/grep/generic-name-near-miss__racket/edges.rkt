#lang racket
(provide (contract-out #:forall (helper) [rename row-id manage (-> helper helper)]))
(define (row-id x) x)
(define (helper x) x)
(define (manage x) x)
(module nested racket/base
  (provide helper)
  (define (helper x) x))
