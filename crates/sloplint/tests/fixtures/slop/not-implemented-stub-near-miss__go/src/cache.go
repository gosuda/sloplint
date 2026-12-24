package store

import (
	"errors"
	"fmt"
)

func Get(entries map[string]string, key string) string {
	return entries[key]
}

func unsupported(feature string) error {
	return fmt.Errorf("%s is not implemented", feature)
}

func ErrNotImplemented() error {
	return errors.New("not implemented")
}

func Remove(key string) {
	panic("cannot remove " + key + " from a read-only cache")
}
