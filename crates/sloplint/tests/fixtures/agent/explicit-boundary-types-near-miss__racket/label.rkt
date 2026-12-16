#lang typed/racket
(provide delivery-label)
(: delivery-label (-> String String String String))
(define (delivery-label recipient city zip-code)
  (string-append "Parcel for " recipient " in " city " " zip-code))
