#lang racket/base
(module+ test
  (sleep 1))

(require racket/match)
(module+ test
  (match-let* ([(? procedure? pause) sleep]
               [(== sleep) pause]
               [(app sleep _) 0]
               [(list (quote sleep) _) '(sleep 1)]
               [`(sleep ,tag) '(sleep active)]
               [(not (list sleep)) 0])
    (sleep 0.001)))
