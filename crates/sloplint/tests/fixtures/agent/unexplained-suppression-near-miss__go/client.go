package client

import "math/rand"

//nolint:gochecknoinits // the registry must be filled before main runs
func init() {
	rand.Seed(1)
}

func Token() int {
	// #nosec G404 -- the token only spreads load, it guards nothing
	return rand.Int()
}

// Callers outside the module still import the old name.
//
//nolint:revive
func Legacy() int {
	return 1
}

func Note() int {
	// nolint comments above each name one linter.
	return 2
}
