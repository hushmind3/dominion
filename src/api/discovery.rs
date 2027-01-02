//! Local network discovery over mDNS/DNS-SD (no cloud, no extra app).
//!
//! Two services are advertised by the PC:
//! - `_dominion._tcp` only while a one-time phone pairing code is active, so
//!   the phone can find the PC on the same Wi-Fi without typing an address.
//! - `_dominion-peer._tcp` while the PC is running, so other DOMINION PCs on
//!   the same Wi-Fi can discover each other for linking and sync.
//!
//! On macOS the services are registered through the system mDNSResponder
//! (`dns-sd -P`): multicast announcements from an unsigned process are dropped
//! by recent macOS versions, while the system responder publishes normally.
//! A small shell keeper stops the helper if this process disappears. Other
//! platforms use the pure-Rust `mdns-sd` responder. Browsing always uses
//! `mdns-sd`, which receives answers from the system responder and from other
//! PCs on the LAN.
use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::sync::{Mutex, OnceLock};

pub const PAIR_SERVICE: &str = "_dominion._tcp.local.";
pub const PEER_SERVICE: &str = "_dominion-peer._tcp.local.";

static DAEMON: OnceLock<Option<ServiceDaemon>> = OnceLock::new();

pub fn daemon() -> Option<&'static ServiceDaemon> {
    DAEMON
        .get_or_init(|| match ServiceDaemon::new() {
            Ok(daemon) => Some(daemon),
            Err(error) => {
                eprintln!("DOMINION local discovery unavailable: {error}");
                None
            }
        })
        .as_ref()
}

/// First private, non-loopback IPv4 on this machine. Advertisers pass it
/// explicitly because the mDNS library's automatic address selection can pick
/// loopback, which a phone or another PC on the Wi-Fi cannot reach.
pub fn local_lan_ipv4() -> Option<std::net::Ipv4Addr> {
    #[cfg(unix)]
    {
        let mut found = None;
        // SAFETY: getifaddrs/freeifaddrs pair with null-checked pointers.
        unsafe {
            let mut interfaces: *mut libc::ifaddrs = std::ptr::null_mut();
            if libc::getifaddrs(&mut interfaces) == 0 && !interfaces.is_null() {
                let mut current = interfaces;
                while !current.is_null() {
                    let interface = &*current;
                    if !interface.ifa_addr.is_null()
                        && (*interface.ifa_addr).sa_family as i32 == libc::AF_INET
                    {
                        let address = &*(interface.ifa_addr as *const libc::sockaddr_in);
                        let ip = std::net::Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr));
                        if ip.is_private() && !ip.is_loopback() && !ip.is_link_local() {
                            found = Some(ip);
                            break;
                        }
                    }
                    current = interface.ifa_next;
                }
                libc::freeifaddrs(interfaces);
            }
        }
        if found.is_some() {
            return found;
        }
    }
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

struct Registration {
    fullname: String,
    #[cfg(target_os = "macos")]
    child: std::process::Child,
}

static REGISTRATIONS: Mutex<Vec<Registration>> = Mutex::new(Vec::new());

/// Registers a service with this PC's same-Wi-Fi IPv4 address. Returns the
/// full service name for later [unregister], or `None` when discovery is
/// unavailable.
pub fn register(
    service_type: &str,
    instance: &str,
    host_label: &str,
    port: u16,
    props: &[(&str, String)],
) -> Option<String> {
    let ip = local_lan_ipv4()?;
    let fullname = format!("{instance}.{service_type}");

    #[cfg(target_os = "macos")]
    {
        let _ = service_type;
        let script = "parent=$0\n\
trap 'if [ -n \"$child\" ]; then kill \"$child\" 2>/dev/null; fi; exit 0' TERM INT HUP\n\
instance=$1; stype=$2; port=$3; host=$4; ip=$5; shift 5\n\
/usr/bin/dns-sd -P \"$instance\" \"$stype\" local. \"$port\" \"$host\" \"$ip\" \"$@\" >/dev/null 2>&1 &\n\
child=$!\n\
while kill -0 \"$parent\" 2>/dev/null; do sleep 0.25; done\n\
kill \"$child\" 2>/dev/null\n";
        let parent = std::process::id().to_string();
        let host = format!("{host_label}.local");
        let port = port.to_string();
        let ip = ip.to_string();
        let txt: Vec<String> = props
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        let mut command = std::process::Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(script)
            .arg(parent)
            .arg(instance)
            .arg(service_type.strip_suffix(".local.").unwrap_or(service_type))
            .arg(port)
            .arg(host)
            .arg(ip)
            .args(txt)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        // Replace any previous advertisement with the same full name first,
        // so the responder never sees two competing registrations.
        unregister(&fullname);
        let child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                eprintln!("DOMINION local discovery register failed: {error}");
                return None;
            }
        };
        if let Ok(mut registry) = REGISTRATIONS.lock() {
            registry.push(Registration { fullname: fullname.clone(), child });
        }
        return Some(fullname);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let daemon = daemon()?;
        let properties: Vec<mdns_sd::TxtProperty> = props
            .iter()
            .map(|(key, value)| mdns_sd::TxtProperty::from((key.to_string(), value.as_str())))
            .collect();
        let host = format!("{host_label}.local.");
        let info = match ServiceInfo::new(
            service_type,
            instance,
            &host,
            ip.to_string().as_str(),
            port,
            properties,
        ) {
            Ok(info) => info,
            Err(error) => {
                eprintln!("DOMINION local discovery info failed: {error}");
                return None;
            }
        };
        unregister(&fullname);
        if let Err(error) = daemon.register(info) {
            eprintln!("DOMINION local discovery register failed: {error}");
            return None;
        }
        if let Ok(mut registry) = REGISTRATIONS.lock() {
            registry.push(Registration { fullname: fullname.clone() });
        }
        Some(fullname)
    }
}

pub fn unregister(fullname: &str) {
    let mut removed = Vec::new();
    {
        let Ok(mut registry) = REGISTRATIONS.lock() else {
            return;
        };
        let mut kept = Vec::with_capacity(registry.len());
        for registration in registry.drain(..) {
            if registration.fullname.eq_ignore_ascii_case(fullname) {
                removed.push(registration);
            } else {
                kept.push(registration);
            }
        }
        *registry = kept;
    }
    for registration in removed {
        #[cfg(target_os = "macos")]
        {
            let mut child = registration.child;
            // SAFETY: child is owned by this registration.
            unsafe {
                libc::kill(child.id() as i32, libc::SIGTERM);
            }
            // Reap outside the registry lock so a slow shell exit never blocks
            // another registration.
            std::thread::spawn(move || {
                for _ in 0..60 {
                    if let Ok(Some(_)) = child.try_wait() {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Some(daemon) = daemon() {
                let _ = daemon.unregister(&registration.fullname);
            }
        }
    }
}

/// Stops every advertised service (called on graceful engine shutdown).
pub fn shutdown() {
    let registrations: Vec<Registration> = REGISTRATIONS
        .lock()
        .map(|mut registry| registry.drain(..).collect())
        .unwrap_or_default();
    for mut registration in registrations {
        #[cfg(target_os = "macos")]
        {
            // SAFETY: child is owned by this registration.
            unsafe {
                libc::kill(registration.child.id() as i32, libc::SIGTERM);
            }
            let _ = registration.child.wait();
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Some(daemon) = daemon() {
                let _ = daemon.unregister(&registration.fullname);
            }
        }
    }
}
