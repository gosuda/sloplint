#lang racket
(provide route)
(define/contract (route origin via destination)
  (-> string? string? string? string?)
  (format "~a via ~a to ~a" origin via destination))
