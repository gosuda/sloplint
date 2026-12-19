package probe

import (
	"context"
	"log/slog"
)

type (
	Flusher interface {
		Flush()
	}
	Settler interface {
		Settle()
		Perform()
	}
	Remote interface {
		slog.Handler
		Close()
	}
)

type (
	relay  struct{ slog.Handler }
	drain  struct{}
	tally  struct{}
	bridge struct{ slog.Handler }
)

var (
	_ slog.Handler = (*relay)(nil)
	_ Flusher      = (*drain)(nil)
	_ Remote       = (*bridge)(nil)
)

func (*relay) Handle(context.Context, slog.Record) error  { return nil }
func (*relay) Process()                                   {}
func (*drain) Flush()                                     {}
func (*drain) Handle()                                    {}
func (*tally) Settle()                                    {}
func (*tally) Perform()                                   {}
func (*bridge) Close()                                    {}
func (*bridge) Handle(context.Context, slog.Record) error { return nil }

func init() {
	type Settler interface{ Settle() }
	var _ Settler = (*tally)(nil)
}
