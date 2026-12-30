package main

import "fmt"

func main() {
	a := 17
	b := 5
	fmt.Println(a+b, a-b, a*b, a/b, a%b)
	var x int = 10
	var y float64 = 3
	fmt.Println(float64(x)+y, float64(x)/2.5, int(y))
	z := 2.5
	z += 1.5
	fmt.Println(z, -a, a > b, a == 17)
	var n int64 = 10000000000
	fmt.Println(n * 2)
	c := 0x1F
	fmt.Println(c, 7/2, 7.0/2.0)
	x++
	x--
	fmt.Println(x, x*3+1)
	fmt.Println(true && false, true || false, !true)
}
