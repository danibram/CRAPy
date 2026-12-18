class Delivery
{
    static int EstimateDays(int distance, bool express, bool weekend)
    {
        if (distance <= 0) return 0;
        if (express && distance < 100) return 1;
        if (weekend)
        {
            if (express || distance < 50) return 2;
            return 4;
        }
        return distance < 100 ? 2 : 3;
    }
}
