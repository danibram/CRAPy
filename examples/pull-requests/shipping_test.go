package shipping

import "testing"

func TestCost(t *testing.T) {
	for _, order := range []struct {
		total   int
		express bool
		want    int
	}{{99, false, 5}, {100, false, 0}, {100, true, 10}} {
		if got := Cost(order.total, order.express); got != order.want {
			t.Errorf("Cost(%d, %t) = %d, want %d", order.total, order.express, got, order.want)
		}
	}
}
