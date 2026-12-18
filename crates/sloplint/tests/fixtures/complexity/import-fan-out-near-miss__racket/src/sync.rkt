#lang racket/base

(require racket/list
         racket/string
         racket/match
         racket/contract
         racket/format
         "store.rkt"
         "queue.rkt"
         "retry.rkt"
         "clock.rkt"
         "codec.rkt"
         "log.rkt"
         "lock.rkt"
         "tmp.rkt"
         "git.rkt"
         "http.rkt")

(define (sync-count)
  1)
