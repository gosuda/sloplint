package sync

import (
	"fmt"
	"runtime"

	"github.com/davecgh/go-spew/spew"
)

func Total(items []int) int {
	spew.Dump(items)
	runtime.Breakpoint()
	fmt.Println("DEBUG:", items)
	fmt.Printf("[DEBUG] %d items\n", len(items))
	return len(items)
}
