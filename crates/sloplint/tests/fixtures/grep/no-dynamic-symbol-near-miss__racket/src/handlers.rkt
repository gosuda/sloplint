#lang racket/base
(provide handler-for run)

(define (handler-for key)
  (dynamic-require "plugins.rkt" 'handle-default))

(define (run ns)
  (eval '(+ 1 2) ns))
