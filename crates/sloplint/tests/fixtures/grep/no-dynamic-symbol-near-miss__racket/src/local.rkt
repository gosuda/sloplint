#lang racket/base
(define (eval form) form)
(define (pick form)
  (eval form))
