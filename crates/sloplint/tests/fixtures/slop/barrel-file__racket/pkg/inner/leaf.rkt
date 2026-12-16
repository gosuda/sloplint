#lang racket
(provide make-widget widget-label)
(define (make-widget label)
  (string-append "widget:" label))
(define widget-label "standard")
