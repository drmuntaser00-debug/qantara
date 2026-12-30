package main

import (
	"errors"
	"fmt"
)

func divmod(a int, b int) (int, int) {
	return a/b, a%b
}

func find(nums []int, target int) (int, error) {
	for i, v := range nums {
		if v == target {
			return i, nil
		}
	}
	return -1, errors.New("not found")
}

func check(n int) error {
	if n < 0 {
		return errors.New("negative")
	}
	return nil
}

func main() {
	q, r := divmod(17, 5)
	fmt.Println(q, r)
	idx, err := find([]int{10, 20, 30}, 20)
	fmt.Println(idx, err == nil)
	idx2, err2 := find([]int{10, 20, 30}, 99)
	fmt.Println(idx2, err2 != nil)
	if err2 != nil {
		fmt.Println(err2)
		fmt.Println(err2.Error())
	}
	_, err3 := find([]int{5}, 7)
	if err3 != nil {
		fmt.Println("missing:", err3.Error())
	}
	if e := check(-1); e != nil {
		fmt.Println("check:", e)
	}
	if e := check(4); e == nil {
		fmt.Println("ok")
	}
}
