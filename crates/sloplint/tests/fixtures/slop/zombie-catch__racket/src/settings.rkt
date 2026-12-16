#lang racket/base
(provide load-config load-settings)

(define (load-config path)
  (with-handlers ([exn:fail:filesystem? (lambda (e) (void))])
    (call-with-input-file path read)))

(define (load-settings path)
  (with-handlers ([exn:fail:filesystem? (lambda (e)
                                          (log-error "settings read failed: ~a" (exn-message e))
                                          (raise e))])
    (call-with-input-file path read)))

(define (load-cache path)
  (with-handlers ([exn:fail? void])
    (call-with-input-file path read)))

(define (ignore-missing path)
  (with-handlers ([exn:fail:filesystem? (lambda (e . rest) (void))])
    (call-with-input-file path read-line)))

(define (ignore-errors thunk)
  (with-handlers* ([exn:fail? (lambda args (void))])
    (thunk)))

(define (load-optional path)
  (with-handlers ([exn:fail? (lambda (#:tag [tag #f] [e #f] [fallback #f]) (void))])
    (call-with-input-file path read)))

(define (load-logged path)
  (with-handlers ([exn:fail? (lambda (e . rest)
                                (log-error "read: ~a" (exn-message e))
                                (raise e))])
    (call-with-input-file path read)))
