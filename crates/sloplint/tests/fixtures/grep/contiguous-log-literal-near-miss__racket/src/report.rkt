#lang racket/base
(provide report-total)

(define (report-total total)
  (log-error "report total mismatch: ~a" total)
  (eprintf "report total: ~a\n" total)
  (log-warning "ledger closed early"))
