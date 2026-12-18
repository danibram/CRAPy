pub fn available(in_stock: u32, reserved: u32) -> u32 {
    in_stock.saturating_sub(reserved)
}

pub fn can_ship(in_stock: u32, reserved: u32, requested: u32) -> bool {
    requested <= available(in_stock, reserved)
}
