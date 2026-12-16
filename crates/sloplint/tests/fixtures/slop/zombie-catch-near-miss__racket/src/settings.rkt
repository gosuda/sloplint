#lang racket/base
(provide load-config load-settings)

(define (load-config path)
  (with-handlers ([exn:fail:filesystem? (lambda (e) #f)])
    (call-with-input-file path read)))

(define (load-settings path)
  (with-handlers ([exn:fail:filesystem? (lambda (e)
                                          (log-error "settings read failed: ~a" (exn-message e))
                                          (hash))])
    (call-with-input-file path read)))

(define (load-cache path)
  (with-handlers ([exn:fail? (lambda (e) (raise e))])
    (call-with-input-file path read)))

(define handlers '([exn:fail? (lambda (e) (void))]))

(define (load-with-context thunk)
  (with-handlers ([exn:fail? (lambda args
                               (log-error "errors: ~a" args)
                               (raise args))])
    (thunk)))

(define (report-failure thunk)
  (with-handlers ([exn:fail? (lambda (e [report (displayln (exn-message e))]) (void))])
    (thunk)))

(define (wrong-arity)
  (with-handlers ([exn:fail? (lambda () (void))]
                  [exn:fail? (lambda (e marks) (void))]
                  [exn:fail? (lambda (e #:tag tag) (void))])
    (void)))
