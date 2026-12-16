module aliased
open util/boolean as B

sig Job {}

pred schedule[j: Job, urgent: one B/Bool, retry: (Bool)] {
  urgent in B/True and retry in B/False
}
