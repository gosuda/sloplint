#lang racket/base
(provide handler-for)

(define (handler-for key)
  (dynamic-require "plugins.rkt" (string->symbol (string-append "handle-" key))))
