package probe

import "context"

type (
	Handler interface {
		Handle(context.Context) error
	}
	Worker interface {
		Handler
		DoWork()
	}
	Port[T any] interface{ HandleData(T) }
	Gate        = Worker
)

type (
	sink        struct{}
	queue       struct{}
	pool        struct{}
	port[T any] struct{}
	hook        func()
)

var (
	_ Handler   = (*sink)(nil)
	_ Gate      = queue{}
	_ Worker    = new(pool)
	_ Port[int] = &port[int]{}
	_ Handler   = hook(nil)
)

func (*sink) Handle(context.Context) error { return nil }
func (queue) Handle(context.Context) error { return nil }
func (queue) DoWork()                      {}
func (*pool) Handle(context.Context) error { return nil }
func (*pool) DoWork()                      {}
func (*port[T]) HandleData(T)              {}
func (hook) Handle(context.Context) error  { return nil }
