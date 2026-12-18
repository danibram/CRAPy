package shipping

func Cost(total int, express bool) int {
	if express {
		return 10
	}
	if total >= 100 {
		return 0
	}
	return 5
}
