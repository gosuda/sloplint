#lang racket/base
(provide report-total)

(define (report-total total)
  (log-error "~a" total)
  (eprintf "~a\n" total))
