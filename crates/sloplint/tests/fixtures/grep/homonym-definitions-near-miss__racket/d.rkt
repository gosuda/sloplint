#lang racket
(provide reconcile-twice)
(define (reconcile-twice entries)
  (for/sum ([entry entries]) entry))
