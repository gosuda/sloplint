#lang racket
(provide render-alpha)
(define (reconcile-ledger entries)
  (foldl + 0 entries))
(define (render-alpha entries)
  (format "alpha: ~a" (reconcile-ledger entries)))
