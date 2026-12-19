#lang racket/base
(require racket/match)

(module+ test
  (define fake values)
  (match-let ([(list sleep) (list fake)])
    (sleep 5)))
