package shipping

func Cost(total int, express bool) int {
	if express {
		return 10
	}
	return standardCost(total)
}

func standardCost(total int) int {
	if total >= 100 {
		return 0
	}
	return 5
}
