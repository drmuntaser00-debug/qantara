package main

import "fmt"

func dayKind(d int) string {
	switch d {
	case 0, 6:
		return "weekend"
	case 1, 2, 3, 4, 5:
		return "weekday"
	default:
		return "unknown"
	}
}

func main() {
	for d := 0; d < 8; d++ {
		fmt.Println(d, dayKind(d))
	}
	name := "rust"
	switch name {
	case "go":
		fmt.Println("go!")
	case "rust":
		fmt.Println("rust!")
	default:
		fmt.Println("other")
	}
	x := 5
	switch {
	case x < 0:
		fmt.Println("negative")
	case x == 0:
		fmt.Println("zero")
	default:
		fmt.Println("positive")
	}
	switch y := x * 2; y {
	case 10:
		fmt.Println("y is 10")
	default:
		fmt.Println("not 10")
	}
	switch x {
	case 1, 2:
		fmt.Println("small")
	case 5:
		fmt.Println("five")
	}
	switch {
	case x > 3:
		fmt.Println("gt three")
	case x > 0:
		fmt.Println("gt zero")
	}
}
