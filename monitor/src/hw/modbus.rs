pub fn vfd_fault_label(code: u16) -> &'static str {
    match code {
        0 => "none",
        1 => "module_fault",
        2 => "overvoltage",
        3 => "temperature_fault",
        4 => "inverter_overload",
        5 => "motor_overload",
        6 => "external_fault",
        10 => "overcurrent_accelerating",
        11 => "overcurrent_decelerating",
        12 => "overcurrent_constant_speed",
        14 => "undervoltage",
        16 => "rs485_communication_fault",
        17 => "brake_tube_fault",
        19 => "dual_cpu_communication_fault",
        22 => "current_detection_fault",
        25 => "output_phase_loss",
        _ => "reserved_or_unknown",
    }
}
