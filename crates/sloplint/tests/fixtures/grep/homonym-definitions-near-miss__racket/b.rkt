#lang racket
(provide render-beta)
(define (reconcile-ledger entries)
  (apply + entries))
(define (render-beta entries)
  (format "beta: ~a" (reconcile-ledger entries)))
