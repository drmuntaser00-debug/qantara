package main

import "fmt"

func classify(n int) string {
	if n < 0 {
		return "neg"
	} else if n == 0 {
		return "zero"
	} else if n%2 == 0 {
		return "even"
	}
	return "odd"
}

func main() {
	for i := 0; i < 5; i++ {
		fmt.Println(i, classify(i-2))
	}
	sum := 0
	for i := 1; i <= 10; i++ {
		if i%3 == 0 {
			continue
		}
		if i > 8 {
			break
		}
		sum += i
	}
	fmt.Println("sum", sum)
	k := 0
	for k < 3 {
		k++
	}
	fmt.Println("k", k)
	count := 0
	for {
		count++
		if count == 4 {
			break
		}
	}
	fmt.Println("count", count)
}
