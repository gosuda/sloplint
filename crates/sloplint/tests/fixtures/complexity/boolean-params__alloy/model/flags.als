module flags
open util/boolean

sig Job {}

pred launch[j: Job, verbose, force: Bool] {
  verbose in True or force in True
}
