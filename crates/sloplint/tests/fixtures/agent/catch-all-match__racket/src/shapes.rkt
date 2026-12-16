#lang racket/base
(require racket/match)
(provide area)

(struct circle (r))
(struct square (s))
(struct triangle (b h))

(define (area shape)
  (match shape
    [(circle r) (* 3 r r)]
    [(square s) (* s s)]
    [_ 0]))
