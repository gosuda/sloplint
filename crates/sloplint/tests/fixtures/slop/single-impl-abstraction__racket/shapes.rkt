#lang racket/base
(require racket/class)

(define shape<%>
  (interface ()
    draw-area))

(define circle%
  (class* object% (shape<%>)
    (init-field radius)
    (super-new)
    (define/public (draw-area)
      (* 3.141592653589793 (* radius radius)))))

(define my-circle (new circle% [radius 2.0]))
(send my-circle draw-area)
