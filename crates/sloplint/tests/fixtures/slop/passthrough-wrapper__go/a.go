package probe
func Greet(name string, loud bool) string {
	return RenderGreeting(name, loud)
}
func RenderGreeting(name string, loud bool) string {
	if loud {
		return name
	}
	return name
}

func LogLine(name string, loud bool) string {
	return RenderLogLine(name, loud)
}

var LogLineHandler = LogLine
