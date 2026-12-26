package client

import "math/rand"

//nolint:gochecknoinits
func init() {
	rand.Seed(1)
}

func Token() int {
	// #nosec G404
	return rand.Int()
}

//nolint
func Legacy() int {
	return 1
}
