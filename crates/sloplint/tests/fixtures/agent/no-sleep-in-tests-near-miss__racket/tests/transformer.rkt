#lang racket/base
(module+ test
  (let-syntax ([sleep (syntax-rules () [(_ seconds) seconds])])
    (sleep 5)))
