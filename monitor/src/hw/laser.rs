pub fn fault_names(bits: u8) -> Vec<&'static str> {
    const FAULTS: [&str; 8] = [
        "output_overcurrent",
        "input_undervoltage",
        "adaptation_fault",
        "ground_fault",
        "dc_source_fault",
        "output_overvoltage",
        "mosfet_fault",
        "chip_fault",
    ];
    (0..8)
        .filter(|bit| bits & (1 << bit) != 0)
        .map(|bit| FAULTS[bit])
        .collect()
}
