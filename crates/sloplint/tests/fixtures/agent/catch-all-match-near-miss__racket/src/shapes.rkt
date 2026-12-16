#lang racket/base
(require racket/match)
(provide area sides kind)

(struct circle (r))
(struct square (s))
(struct triangle (b h))

(define (area shape)
  (match shape
    [(circle r) (* 3 r r)]
    [(square s) (* s s)]
    [(triangle b h) (/ (* b h) 2)]))

(define (sides n)
  (match n
    [3 'triangle]
    [4 'square]
    [_ 'polygon]))

(define (kind shape)
  (case shape
    [(circle) 'round]
    [else 'angular]))
