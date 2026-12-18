#lang racket/base
(define (exit-now v) v)
(define (submit cancelled?)
  (let/ec done
    (cond [cancelled? (done 'cancelled)]
          [else 'active])))
(define (finish cancelled?)
  (cond [cancelled? (exit-now 'cancelled)]
        [else (displayln "active")])
  'ready)
