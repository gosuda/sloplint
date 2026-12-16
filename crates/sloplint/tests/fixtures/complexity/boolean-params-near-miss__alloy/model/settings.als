module model/settings
open model/switch

sig Job {}

pred launch[j: Job, verbose, force: Bool] {
  verbose in On or force in On
}
