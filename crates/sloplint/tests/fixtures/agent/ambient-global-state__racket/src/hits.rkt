#lang racket/base
(provide record-hit! retry-budget!)

(define hit-count 0)

(define (record-hit!)
  (set! hit-count (add1 hit-count))
  hit-count)

(define retries 0)

(define (retry-budget!)
  (define raw (getenv "MAX_RETRIES"))
  (set! retries (if raw (string->number raw) 3))
  retries)

(require racket/match)
(define limit 0)
(define seen 0)
(define step 0)

(define (reset! records)
  (match-let ([(list limit) (begin (set! limit 1) (list limit))])
    (set! limit 2))
  (match records
    [(list seen) (set! seen 3)]
    [_ (set! seen 4)])
  (let ()
    (define ((advance step) value) (+ step value))
    (define-values (total delta) (values 1 2))
    (set! total ((advance 1) total))
    (set! step ((advance delta) total))))
