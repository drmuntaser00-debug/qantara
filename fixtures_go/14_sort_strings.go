package main

import (
	"fmt"
	"slices"
	"sort"
	"strconv"
	"strings"
)

func main() {
	nums := []int{5, 2, 9, 1, 5, 6}
	sort.Ints(nums)
	fmt.Println(nums)
	more := []int{4, 1, 3}
	slices.Sort(more)
	fmt.Println(more, slices.Contains(more, 3), slices.Index(more, 9))
	words := []string{"pear", "apple", "fig", "banana"}
	sort.Strings(words)
	fmt.Println(words)
	counts := map[string]int{"b": 2, "a": 1, "c": 3}
	keys := []string{}
	for k := range counts {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	for _, k := range keys {
		fmt.Println(k, counts[k])
	}
	t := strings.TrimSpace("  Hello, Qantara World  ")
	fmt.Println(strings.LastIndex(t, "a"), strings.LastIndex(t, "zzz"))
	fmt.Println(strings.TrimPrefix(t, "Hello"), "|", strings.TrimSuffix(t, "World"), "|")
	fmt.Println(strings.ToTitle("go rust"))
	fmt.Println(strings.Count(t, "a"), strings.Fields(t))
	fmt.Println(strconv.FormatInt(255, 16), strconv.FormatInt(10, 2), strconv.FormatInt(42, 10))
	v, err := strconv.ParseInt("ff", 16, 64)
	fmt.Println(v, err == nil)
	v2, err2 := strconv.ParseInt("zz", 16, 64)
	fmt.Println(v2, err2 != nil)
}
