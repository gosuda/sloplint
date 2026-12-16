#lang racket/base

(require (only-in "util.rkt" helper)
         (rename-in "util.rkt" [helper helper-twice])
         (prefix-in u: "util.rkt"))

(define (sync-count)
  (+ (helper 1) (helper-twice 2) (u:helper 3)))
