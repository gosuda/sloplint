package sync

import (
	"fmt"
	"log"
	"os"
)

func Total(items []int) int {
	fmt.Println("total", len(items))
	fmt.Println("Debug mode is on")
	log.Printf("[DEBUG] %d items", len(items))
	return len(items)
}

func Debugf(format string, args ...any) {
	fmt.Printf("DEBUG: "+format, args...)
}

func Level() string {
	if level := os.Getenv("LEVEL"); level != "" {
		return level
	}
	return "DEBUG"
}
