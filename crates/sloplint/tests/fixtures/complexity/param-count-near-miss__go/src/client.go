package client

import "strings"

func Connect(host string, port string, user string, password string, database string, schema string, timezone string) string {
	return strings.Join([]string{host, port, user, password, database, schema, timezone}, " ")
}
