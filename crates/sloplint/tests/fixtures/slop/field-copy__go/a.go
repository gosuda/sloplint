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

func (p Raw) Shadowed() func(Raw) Point {
	return func(p Raw) Point {
		return Point{X: p.X, Y: p.Y, W: p.W, H: p.H}
	}
}

type Row struct {
	A int
	B int
	C int
	D int
	E int
	F int
	G int
}

func ResetPartial(r Row) Row {
	return Row{A: r.A, B: r.B, C: r.C, D: r.D, E: r.E, F: r.F}
}
