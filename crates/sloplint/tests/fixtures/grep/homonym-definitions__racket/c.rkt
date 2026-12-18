#lang racket
(provide reconcile-ledger)
(define (reconcile-ledger entries)
  (for/sum ([entry entries]) entry))
