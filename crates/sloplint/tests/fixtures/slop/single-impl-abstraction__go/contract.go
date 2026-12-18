package stream
type sender interface { send() }
var _ sender = (*device)(nil)
