package main

import "fmt"
import "math"

func main() {
	fmt.Printf("%d %d %d\n", 1, 26, 100)
	fmt.Printf("[%5d] [%-5d] [%05d]\n", 42, 42, 42)
	fmt.Printf("%s|%10s|%-10s|\n", "go", "left", "right")
	fmt.Printf("%q %t %v %c\n", "quote", false, 3.5, 'A')
	fmt.Printf("%f %.2f %.0f\n", 3.14159, 2.71828, 1.5)
	fmt.Printf("100%% done\n")
	s := fmt.Sprintf("%s=%d (%.1f)", "pi", 3, 3.14159)
	fmt.Println(s, len(s))
	fmt.Println(math.Sqrt(16), math.Abs(-2.5), math.Floor(2.9), math.Ceil(2.1))
	fmt.Println(math.Max(3, 7), math.Min(3, 7), math.Pow(2, 10))
	fmt.Println(math.Pi)
	fmt.Printf("%v %v %v\n", 7, "x", []string{"a", "b"})
}
