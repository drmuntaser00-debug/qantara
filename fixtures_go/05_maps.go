package main

import "fmt"

func main() {
	ages := map[string]int{"alice": 30, "bob": 25}
	fmt.Println(ages["alice"], ages["bob"], ages["carol"])
	ages["carol"] = 41
	fmt.Println(len(ages), ages["carol"])
	delete(ages, "bob")
	fmt.Println(len(ages))
	v, ok := ages["alice"]
	fmt.Println(v, ok)
	_, ok2 := ages["bob"]
	fmt.Println(ok2)
	counts := make(map[int]int)
	counts[1] = 10
	counts[1] += 5
	fmt.Println(counts[1])
	prices := map[string]float64{"a": 1.5, "b": 2}
	fmt.Println(prices["a"], prices["b"], prices["z"])
	total := 0
	for _, a := range ages {
		total += a
	}
	fmt.Println(total)
	for k := range prices {
		if k == "a" {
			fmt.Println("found a")
		}
	}
	scores := map[string]int{}
	scores["x"] = 1
	fmt.Println(len(scores), scores["x"], scores["y"])
}
