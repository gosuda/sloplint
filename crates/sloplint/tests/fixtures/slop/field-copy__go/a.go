package probe

type Point struct {
	X int
	Y int
	W int
	H int
}

type Raw struct {
	X int
	Y int
	W int
	H int
}

func Convert(p Raw) Point {
	return Point{X: p.X, Y: p.Y, W: p.W, H: p.H}
}

func Reset(p Raw) Raw {
	return Raw{X: p.X, Y: p.Y, W: p.W, H: 0}
}

func (p Raw) Clone() Raw {
	return Raw{X: p.X, Y: p.Y, W: p.W, H: p.H}
}

func (p Raw) Captured() func() Raw {
	return func() Raw {
		return Raw{X: p.X, Y: p.Y, W: p.W, H: p.H}
	}
}

func (p Raw) Shadowed() func(Raw) Raw {
	return func(p Raw) Raw {
		return Raw{X: p.X, Y: p.Y, W: p.W, H: p.H}
	}
}
