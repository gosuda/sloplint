#lang racket/base

(require (rename-in "util.rkt" [helper aid]))

(define (sync-count)
  (aid 1))
