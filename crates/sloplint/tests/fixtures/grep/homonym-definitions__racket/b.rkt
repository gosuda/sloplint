#lang racket
(provide reconcile-ledger summarize-batch)
(define (reconcile-ledger entries)
  (apply + entries))
(define (summarize-batch entries)
  (length entries))
