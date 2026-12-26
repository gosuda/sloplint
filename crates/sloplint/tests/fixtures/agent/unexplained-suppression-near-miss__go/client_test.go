package client

import "testing"

//nolint:paralleltest
func TestToken(t *testing.T) {
	if Token() < 0 {
		t.Fatal("negative token")
	}
}
