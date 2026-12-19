#lang racket/base
(require racket/class)
(define display<%> (interface () draw))
(define canvas% (class* object% (display<%>) (super-new) (define/public (draw) 1)))
(provide (except-out (all-defined-out) display<%>))
