#lang racket/base
(define (submit cancelled?)
  (let/ec done
    (cond [cancelled? (done 'cancelled)]
          [else (displayln "active")])
    'ready))
