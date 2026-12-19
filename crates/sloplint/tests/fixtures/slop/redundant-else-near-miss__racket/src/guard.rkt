#lang racket/base
(define (submit cancelled?)
  (let/ec done
    (cond [cancelled? (displayln "cancelled")]
          [else (displayln "active")])
    'ready))
