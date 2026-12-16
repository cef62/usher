//! Throwaway entry-gate probe for M8 (spec 7.0.1). Never run by agents except `uids`.
use std::io::Write;
use std::process::Command;
use std::time::{Duration, Instant};

use objc2_foundation::NSString;
use objc2_io_bluetooth::IOBluetoothDevice;
use usher_core::Transport;
use usher_coreaudio::{AudioSystem, CoreAudioSystem};

fn log(line: &str) {
    println!("{line}");
    let path = format!(
        "{}/Library/Logs/usher-bt-probe.log",
        std::env::var("HOME").unwrap_or_default()
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

fn hex12(s: &str) -> String {
    s.chars()
        .filter(|c| *c != ':' && *c != '-')
        .collect::<String>()
        .to_lowercase()
}

fn redact(addr: &str) -> String {
    let h = hex12(addr);
    let tail = if h.len() >= 4 {
        format!("{}-{}", &h[h.len() - 4..h.len() - 2], &h[h.len() - 2..])
    } else {
        "??-??".into()
    };
    format!("xx-xx-xx-xx-{tail}")
}

fn uids() {
    let profiler = Command::new("system_profiler")
        .args(["SPBluetoothDataType", "-json"])
        .output();
    let profiler = profiler
        .map(|o| hex12(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    let scan = CoreAudioSystem::new().scan().expect("scan");
    for d in scan
        .snapshot
        .devices
        .iter()
        .filter(|d| d.transport == Transport::Bluetooth)
    {
        let addr = d.uid.as_str().split(':').next().unwrap_or("");
        let groups: Vec<&str> = addr.split('-').collect();
        let ok = groups.len() == 6
            && groups
                .iter()
                .all(|g| g.len() == 2 && g.chars().all(|c| c.is_ascii_hexdigit()));
        let found = ok && profiler.contains(&hex12(addr));
        let yes = |b| if b { "yes" } else { "no" };
        log(&format!(
            "{}: uid shape {}; address in system_profiler: {}",
            d.name,
            if ok { "ok" } else { "unexpected" },
            yes(found)
        ));
    }
}

/// Runs the open/close call on the current thread; returns after logging the result.
fn call(connect: bool, addr: &str, poll: bool) {
    let ns = NSString::from_str(addr);
    // SAFETY: `ns` is a valid NSString; the call returns a retained device or None.
    let Some(dev) = (unsafe { IOBluetoothDevice::deviceWithAddressString(Some(&ns)) }) else {
        return log(&format!("{}: no device for address", redact(addr)));
    };
    let t = Instant::now();
    // SAFETY: `dev` is a live IOBluetoothDevice; both methods are synchronous.
    let ret = unsafe {
        if connect {
            dev.openConnection()
        } else {
            dev.closeConnection()
        }
    };
    let ms = t.elapsed().as_millis();
    // SAFETY: `dev` is live.
    let now = unsafe { dev.isConnected() };
    let verb = if connect { "connect" } else { "disconnect" };
    log(&format!(
        "{verb} {}: IOReturn 0x{:08x}, {ms} ms, isConnected {now}",
        redact(addr),
        ret as u32
    ));
    if poll {
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(500));
            // SAFETY: `dev` is live.
            if unsafe { dev.isConnected() } == connect {
                break;
            }
        }
        // SAFETY: `dev` is live.
        log(&format!("{verb} after wait: isConnected {}", unsafe {
            dev.isConnected()
        }));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    let addr = args.get(2).cloned().unwrap_or_default();
    match mode {
        "uids" => uids(),
        // The thread has no run loop; the main thread only joins, so it never runs one either.
        "connect" | "disconnect" => {
            let connect = mode == "connect";
            std::thread::spawn(move || call(connect, &addr, true))
                .join()
                .expect("probe thread");
        }
        "connect-main" => call(true, &addr, false),
        _ => eprintln!(
            "usage: bt_probe uids | connect <addr> | disconnect <addr> | connect-main <addr>"
        ),
    }
}
