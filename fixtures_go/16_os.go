package main

import (
	"fmt"
	"os"
)

func main() {
	args := os.Args
	fmt.Println(len(args) >= 0)
	fmt.Println("before exit")
	os.Exit(0)
	fmt.Println("never printed")
}
