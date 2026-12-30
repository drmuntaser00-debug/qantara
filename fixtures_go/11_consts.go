package main

import "fmt"

const Pi = 3.14159
const Answer int = 42
const Greeting = "hello"

const (
	KB = 1024
	MB = KB * 1024
)

func main() {
	fmt.Println(Answer, Pi)
	fmt.Println(Greeting, len(Greeting))
	fmt.Println(MB, KB*2)
	const local = 7
	fmt.Println(local * 6)
	var x int = Answer
	x++
	fmt.Println(x)
	y := Pi * 2
	fmt.Printf("%.4f\n", y)
	fmt.Println(Answer/5, Answer%5)
}
