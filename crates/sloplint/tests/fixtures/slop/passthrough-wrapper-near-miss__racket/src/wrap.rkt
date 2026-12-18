#lang racket/base
(provide greet)

(define (render-greeting name loud)
  (if loud (string-append name "!") name))

(define (greet name loud)
  (render-greeting loud name))
