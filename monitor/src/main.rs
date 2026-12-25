//! Read-only LIBS-DX telemetry. No device commands in this build.
mod answers;
mod config;
mod device;
mod hw;
mod observe;
mod rules;
mod s2;
mod store;
mod telemetry;
use std::path::PathBuf;
pub fn now() -> String {
    let z = jiff::Zoned::now();
    let t = jiff::Timestamp::from_second(z.timestamp().as_second()).unwrap_or(z.timestamp());
    t.display_with_offset(z.offset()).to_string()
}

fn config_path(args: &[String]) -> PathBuf {
    if let Some(i) = args.iter().position(|a| a == "--config")
        && let Some(p) = args.get(i + 1)
    {
        return PathBuf::from(p);
    }
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("config").join("libs-dx.toml")));
    match beside_exe {
        Some(p) if p.is_file() => p,
        _ => PathBuf::from("config").join("libs-dx.toml"),
    }
}

#[tokio::main(worker_threads = 3)]
async fn main() {
    let args: Vec<_> = std::env::args().collect();
    let Some(cmd) = args.get(1) else {
        eprintln!(
            "libs-dx telemetry-send|telemetry-watch|telemetry-decode|telemetry-convert|telemetry-bench [--config PATH]"
        );
        std::process::exit(2)
    };
    let cfg = config::Config::load(&config_path(&args)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    if let Err(e) = telemetry::run(cmd, &args, cfg).await {
        eprintln!("{e}");
        std::process::exit(2)
    }
}
