#lang racket
(begin
  (provide (contract-out [rename helper trim-row (-> integer? integer?)])
           (prefix-out api: (protect-out handle))
           (except-out (combine-out manage do-work) manage)))
(define (helper row) row)
(define (handle n) n)
(define (manage n) n)
(define (do-work n) n)
