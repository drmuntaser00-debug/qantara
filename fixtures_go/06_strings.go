package main

import (
	"fmt"
	"strconv"
	"strings"
)

func main() {
	s := "  Hello, Qantara World  "
	t := strings.TrimSpace(s)
	fmt.Println(t)
	fmt.Println(strings.ToUpper(t))
	fmt.Println(strings.ToLower("ABC"))
	fmt.Println(strings.Contains(t, "Qantara"), strings.HasPrefix(t, "Hello"), strings.HasSuffix(t, "World"))
	parts := strings.Split("a,b,c", ",")
	fmt.Println(parts, len(parts))
	fmt.Println(strings.Join(parts, "-"))
	fmt.Println(strings.Index(t, "Qantara"), strings.Index(t, "zzz"))
	fmt.Println(strings.ReplaceAll("one two one", "one", "1"))
	fmt.Println(strings.Repeat("ab", 3), strings.Count("banana", "an"))
	fmt.Println(strings.Fields("  x  y z "))
	fmt.Println("go" + " " + "rust", len("hello"))
	fmt.Println(t[0], t[1:5])
	n, _ := strconv.Atoi("123")
	fmt.Println(n, n+1)
	m, _ := strconv.Atoi("not-a-number")
	fmt.Println(m)
	f, _ := strconv.ParseFloat("3.25", 64)
	fmt.Println(f, strconv.Itoa(45), strconv.Quote("hi"))
	fmt.Println(strconv.FormatFloat(3.14159, 'f', 2, 64))
}
