package main

import "fmt"

type Point struct {
	X int
	Y int
}

func (p Point) Sum() int {
	return p.X + p.Y
}

func (p Point) Scaled(k int) Point {
	return Point{X: p.X * k, Y: p.Y * k}
}

func (p *Point) Move(dx int, dy int) {
	p.X += dx
	p.Y += dy
}

type Counter struct {
	Name  string
	Count int
}

func (c *Counter) Inc() {
	c.Count++
}

func main() {
	p := Point{X: 3, Y: 4}
	fmt.Println(p.X, p.Y, p.Sum())
	q := p.Scaled(2)
	fmt.Println(q.X, q.Y, q.Sum())
	p.Move(1, -1)
	fmt.Println(p.X, p.Y)
	var z Point
	fmt.Println(z.X, z.Y, z.Sum())
	pt := &Point{X: 10, Y: 20}
	pt.Move(5, 5)
	fmt.Println(pt.X, pt.Y, pt.Sum())
	c := Counter{Name: "clicks"}
	c.Inc()
	c.Inc()
	fmt.Println(c.Name, c.Count)
	fmt.Println(Point{X: 1, Y: 2}.Sum())
}
