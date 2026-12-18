#lang racket
(provide reconcile-ledger format-report)
(define (reconcile-ledger entries)
  (foldl + 0 entries))
(define (format-report entries)
  (format "total: ~a" (reconcile-ledger entries)))
