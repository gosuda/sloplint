module flags
open util/boolean

sig Job {}

pred launch[j: Job, verbose: lone Bool, force: some Bool] {
  verbose in True or force in True
}

pred batch[jobs: set Job, flags: set Bool, order: seq Bool, table: Job -> Bool] {
  some flags and some order and some table
}

pred notify[j: Job, loud: Bool, quiet: lone Bool] {
  loud in True and no quiet
}
