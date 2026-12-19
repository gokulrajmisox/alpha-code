fn main() {
    println!(
        "entry_future_bytes={}",
        std::mem::size_of_val(&alpha_code::run())
    );
    println!(
        "wrapped_entry_future_bytes={}",
        std::mem::size_of_val(&async { alpha_code::run().await })
    );
    println!(
        "bus_event_bytes={}",
        std::mem::size_of::<alpha_code::bus::BusEvent>()
    );
}
