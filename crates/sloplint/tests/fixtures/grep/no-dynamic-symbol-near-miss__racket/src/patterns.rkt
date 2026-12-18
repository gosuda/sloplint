#lang racket/base
(require racket/match)

(define (run evaluator form)
  (match-define (vector (app values eval)) evaluator)
  (eval form))

(define choose
  (match-lambda
    [(list dynamic-require name) (dynamic-require 'plugins name)]))

(define (lookup key)
  (letrec-syntax ([namespace-variable-value (syntax-rules () [(_ id) id])])
    (namespace-variable-value key)))
