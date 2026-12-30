package main

import "fmt"

func add(a int, b int) int {
	return a + b
}

func sumTo(n int) int {
	total := 0
	for i := 1; i <= n; i++ {
		total += i
	}
	return total
}

func greet(name string, times int) string {
	out := "hi " + name
	for i := 1; i < times; i++ {
		out += "!"
	}
	return out
}

func max2(a, b int) int {
	if a > b {
		return a
	}
	return b
}

func isEven(n int) bool {
	return n%2 == 0
}

func fib(n int) int {
	if n < 2 {
		return n
	}
	return fib(n-1) + fib(n-2)
}

func describe(n int) string {
	switch {
	case n < 0:
		return "negative"
	case isEven(n):
		return "even"
	default:
		return "odd"
	}
}

func main() {
	fmt.Println(add(2, 3), sumTo(10), max2(9, 4), max2(-1, -7))
	fmt.Println(greet("go", 1), greet("go", 4))
	fmt.Println(isEven(4), isEven(7))
	for i := 0; i < 8; i++ {
		fmt.Print(fib(i), " ")
	}
	fmt.Println()
	fmt.Println(describe(-5), describe(8), describe(9))
}
