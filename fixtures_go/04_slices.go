package main

import "fmt"

func main() {
	nums := []int{3, 1, 4}
	nums = append(nums, 1, 5)
	fmt.Println(nums, len(nums))
	words := []string{"go", "rust"}
	words = append(words, "qantara")
	fmt.Println(words, len(words))
	for i := 0; i < len(nums); i++ {
		fmt.Print(nums[i], " ")
	}
	fmt.Println()
	for i, v := range nums {
		fmt.Println(i, v*2)
	}
	for _, w := range words {
		fmt.Println(w)
	}
	part := nums[1:4]
	fmt.Println(part, part[0], part[2:])
	empty := make([]int, 3)
	fmt.Println(empty, len(empty))
	more := make([]int, 0)
	more = append(more, 9)
	fmt.Println(more)
	arr := [3]int{7, 8, 9}
	fmt.Println(arr, arr[1], len(arr))
	extra := []string{"x"}
	words = append(words, extra...)
	fmt.Println(words)
}
