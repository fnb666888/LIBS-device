#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The device answered and the reply was valid.
    Ok,
    /// The device did not answer validly (bad frame, wrong port, SDK error).
    DeviceError,
    /// The COM port or SDK is held by another program (for example the legacy GUI).
    PortBusy,
    /// The call did not finish in time.
    Timeout,
    /// Device access is unavailable on this machine (not Windows, or the access thread failed).
    AgentMissing,
    /// Internal: the reply was not a JSON object.
    BadOutput,
}
