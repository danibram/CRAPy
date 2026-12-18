package shipping

func Cost(total int, express bool) int {
	if express {
		return 10
	}
	return 5
}
