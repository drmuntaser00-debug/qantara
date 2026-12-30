package main

import (
	"fmt"
	"strings"
)

func main() {
	i := 7
	f := float64(i) / 2.0
	c := 3.99
	fmt.Println(f, int(f), int(c))
	r := rune(65)
	fmt.Println(string(r), string(rune(97)))
	s := "Qantara"
	b := []byte(s)
	fmt.Println(len(b), b[0], b[1])
	fmt.Println(string(b))
	b[0] = 113
	fmt.Println(string(b))
	fmt.Println(strings.ToUpper(string(b)))
	bs := []byte("h\u00e9llo")
	fmt.Println(len(bs), string(bs[:1]))
	sum := 0
	for _, b2 := range []byte("abc") {
		sum += int(b2)
	}
	fmt.Println(sum)
	nums := []int{1, 2, 3}
	cp := make([]int, 3)
	n := copy(cp, nums)
	fmt.Println(n, cp)
}
