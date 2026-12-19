package probe

func DescribeType(v any) string {
	switch t := v.(type) {
	case int:
		_ = t
		return "int"
	case string:
		return "string"
	default:
		return "other"
	}
}

func Choose(ch1, ch2 chan int) int {
	select {
	case v := <-ch1:
		return v
	case v := <-ch2:
		return v
	default:
		return -1
	}
}

func ClassifyString(s string) string {
	switch s {
	case "a":
		return "A"
	case "b":
		return "B"
	default:
		return "other"
	}
}
