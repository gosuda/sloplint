#lang racket
(provide reconcile-once)
(define (reconcile-once entries)
  (for/sum ([entry entries]) entry))
