mod stock;

#[test]
fn reservations_reduce_the_quantity_we_can_ship() {
    assert!(stock::can_ship(10, 4, 6));
    assert!(!stock::can_ship(10, 4, 7));
    assert!(!stock::can_ship(3, 5, 1));
}
