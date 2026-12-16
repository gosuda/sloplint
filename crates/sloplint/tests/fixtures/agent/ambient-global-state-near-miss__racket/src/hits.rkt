#lang racket/base
(provide record-hit! read-limit)

(define hit-count 0)
(define retries 0)

(define (record-hit!)
  (define hit-count 1)
  (set! hit-count (add1 hit-count))
  hit-count)

(define (read-limit)
  (let ([retries 0])
    (set! retries (string->number (or (getenv "MAX_RETRIES") "3")))
    retries))

(define (shadowed retries)
  (set! retries 4)
  retries)

(define template '(set! hit-count 2))

(require racket/match)
(define (count-hits records)
  (match-let* ([(list (? number? hit-count)) records]
               [initial (begin (set! hit-count (add1 hit-count)) hit-count)])
    (set! hit-count (add1 initial))
    hit-count))

(define (update-retries record)
  (match-define (cons retries _) record)
  (set! retries 2)
  (set! retries (add1 retries))
  retries)

(define (adjust limits)
  (match limits
    [(list retries) (set! retries 1)]
    [_ (void)])
  ((match-lambda [(vector hit-count) (set! hit-count 2)]) (vector 0)))

(define (adjust-local)
  (let ()
    (define ((advance step) value) (+ step value))
    (define-values (hit-count retries) (values 1 2))
    (set! retries ((advance 1) retries))
    (set! hit-count ((advance 2) hit-count))
    (set! retries ((advance 3) retries))
    (values hit-count retries)))
