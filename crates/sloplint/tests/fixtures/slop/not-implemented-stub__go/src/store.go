package store

import "errors"

func Load(key string) string {
	panic("not implemented")
}

func Save(key string, value string) {
	// TODO: write to disk
	panic("TODO: implement Save")
}

func Find(key string) (string, error) {
	return "", errors.New("not implemented")
}
