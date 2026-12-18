#lang typed/racket
(provide route)
(define (route [origin : String] [via : Integer] [destination : String]) : String
  (format "~a via ~a to ~a" origin via destination))
