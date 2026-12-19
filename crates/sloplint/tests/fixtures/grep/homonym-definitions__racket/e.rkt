#lang racket
(provide reconcile-ledger)
(define (reconcile-ledger entries)
  (cond [(null? entries) 0]
        [else (+ (car entries) (reconcile-ledger (cdr entries)))]))
