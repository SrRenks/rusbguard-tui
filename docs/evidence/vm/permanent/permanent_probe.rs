use std::io::{self, Write};
use std::time::Duration;
use tokio::time::timeout;
use zbus::proxy;

#[proxy(
    default_service = "org.usbguard1",
    default_path = "/org/usbguard1/Devices",
    interface = "org.usbguard.Devices1"
)]
trait UsbGuardDevices {
    #[zbus(name = "applyDevicePolicy", no_autostart, allow_interactive_auth)]
    fn apply_device_policy(&self, id: u32, target: u32, permanent: bool) -> zbus::Result<u32>;
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: permanent_probe ID TARGET PERMANENT [TIMEOUT_SECS] [LINGER_SECS]");
        std::process::exit(2);
    }
    let id: u32 = args[1].parse().expect("device id");
    let target: u32 = args[2].parse().expect("target");
    let permanent: bool = args[3] != "0";
    let timeout_secs: u64 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(120);
    let linger_secs: u64 = args.get(5).and_then(|v| v.parse().ok()).unwrap_or(0);
    let connection = match zbus::Connection::system().await {
        Ok(connection) => connection,
        Err(error) => { println!("CONNECT_ERR {error}"); std::process::exit(2); }
    };
    let proxy = match UsbGuardDevicesProxy::new(&connection).await {
        Ok(proxy) => proxy,
        Err(error) => { println!("PROXY_ERR {error}"); std::process::exit(2); }
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    match timeout(Duration::from_secs(timeout_secs), proxy.apply_device_policy(id, target, permanent)).await {
        Ok(Ok(rule_id)) => { println!("OK {rule_id}"); let _ = io::stdout().flush(); }
        Ok(Err(error)) => { println!("ERR {error:?}"); let _ = io::stdout().flush(); }
        Err(_) => {
            println!("TIMEOUT"); let _ = io::stdout().flush();
            if linger_secs > 0 {
                tokio::time::sleep(Duration::from_secs(linger_secs)).await;
                println!("LINGER_DONE"); let _ = io::stdout().flush();
            }
        }
    }
}
