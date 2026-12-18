pub fn available(in_stock: u32, reserved: u32) -> u32 {
    in_stock.saturating_sub(reserved)
}
