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

(define square%
  (class* object% (shape<%>)
    (init-field side)
    (super-new)
    (define/public (draw-area)
      (* side side))))

(define my-circle (new circle% [radius 2.0]))
(define my-square (new square% [side 3.0]))
(+ (send my-circle draw-area) (send my-square draw-area))
