#lang racket/base
(require racket/class)

(provide user% user-dto% to-dto)

(define user%
  (class object%
    (init-field name age email phone)
    (super-new)))

(define user-dto%
  (class object%
    (init-field name age email phone)
    (super-new)))

(define (to-dto user contact)
  (new user-dto%
       [name (get-field name user)]
       [age (get-field age user)]
       [email (get-field email contact)]
       [phone (get-field phone user)]))
