#lang racket/base
(require racket/match)

(struct entry (key value))
(define count 0)

(define (adjust! record)
  (match record
    [(entry _ count) (set! count 1)]
    [(hash 'count count) (set! count 2)]
    [`(count ,count) (set! count 3)]
    [_ (void)]))

(define (adjust-pair! row data)
  (match* (row data)
    [((struct entry (_ count)) (hash* ['count previous]))
     (set! count (add1 previous))]))

(define (adjust-values! row data)
  (match-let next ([(struct* entry ([value count])) row])
    (set! count (add1 count)))
  (match-let ([(hash-table ('count count)) data])
    (set! count (add1 count))))

(adjust! (entry 'count 0))
(adjust! (hash 'count 0))
(adjust! '(count 0))
(adjust-pair! (entry 'count 0) (hash 'count 1))
(adjust-values! (entry 'count 0) (hash 'count 1))
(unless (zero? count) (error 'count "changed outside match"))
