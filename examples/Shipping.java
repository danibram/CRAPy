class Shipping {
    int cost(int weight, boolean express, boolean member) {
        int base = weight * 2;
        if (express && weight > 5) {
            return base + 10;
        }
        if (member) {
            return base;
        }
        return base + 10;
    }

    int tax(int price, boolean exempt) {
        if (exempt) {
            return 0;
        }
        return price / 5;
    }
}
