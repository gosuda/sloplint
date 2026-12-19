#lang typed/racket
(provide delivery-label)
(define (delivery-label [recipient : String] [city : String] [zip-code : String])
  (string-append "Parcel for " recipient " in " city " " zip-code))
