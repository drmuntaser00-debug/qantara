package main

import "fmt"

func main() {
	fmt.Println("Hello, Qantara!")
	fmt.Println("Go to Rust", 42, true)
	fmt.Printf("x=%d s=%s f=%.2f b=%t\n", 7, "ok", 3.14159, true)
	fmt.Printf("v=%v q=%q\n", []int{1, 2, 3}, "hi")
	fmt.Println()
}
