package main

import "fmt"

func greet() {
	fmt.Println("start greet")
	defer fmt.Println("defer 1")
	defer fmt.Println("defer 2")
	defer fmt.Println("defer 3")
	fmt.Println("end greet")
}

func withReturn(x int) int {
	defer fmt.Println("cleanup", x)
	if x > 0 {
		fmt.Println("positive")
		return x * 2
	}
	fmt.Println("non-positive")
	return 0
}

func main() {
	greet()
	fmt.Println(withReturn(5))
	fmt.Println(withReturn(-2))
}
