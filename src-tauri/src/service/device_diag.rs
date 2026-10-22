//! Raw TCP capture, for when the PUSH log stays empty.
//!
//! An empty activity log has two very different causes that look identical from the
//! app: nothing is arriving at this machine at all, or something *is* arriving but
//! the HTTP layer rejects it before any handler runs — a device speaking a slightly
//! different dialect, sending no Host header, or opening a connection and saying
//! nothing. Guessing between those wastes hours.
//!
//! This binds a second port and logs every TCP connection with a preview of the
//! first bytes, before any parsing. Point the terminal at it temporarily and the
//! answer is unambiguous: bytes appear and we can read exactly what the device
//! sends, or nothing appears and the problem is the network path.

use crate::service::device_log;
use once_cell::sync::OnceCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

static CAPTURE_RUNNING: OnceCell<Arc<AtomicBool>> = OnceCell::new();

fn flag() -> Arc<AtomicBool> {
    CAPTURE_RUNNING
        .get_or_init(|| Arc::new(AtomicBool::new(false)))
        .clone()
}

pub fn is_running() -> bool {
    flag().load(Ordering::SeqCst)
}

pub fn stop() {
    flag().store(false, Ordering::SeqCst);
    device_log::info("Raw capture stopped");
}

/// Renders bytes so a reader can tell protocol text from binary noise.
///
/// Printable ASCII is shown as-is because a ZK terminal's request is human
/// readable and the interesting detail is usually right there in the first line.
pub fn preview(bytes: &[u8]) -> String {
    let text: String = bytes
        .iter()
        .take(400)
        .map(|&b| match b {
            b'\r' => '\u{21b5}',
            b'\n' => '\u{00b6}',
            0x20..=0x7e => b as char,
            _ => '.',
        })
        .collect();
    if bytes.len() > 400 {
        format!("{}... ({} bytes total)", text, bytes.len())
    } else {
        format!("{} ({} bytes)", text, bytes.len())
    }
}

/// Starts the capture listener. Idempotent: a second call while running is ignored.
pub fn start(port: u16) -> Result<(), String> {
    let running = flag();
    if running.swap(true, Ordering::SeqCst) {
        return Err("Raw capture is already running".to_string());
    }

    let addr = format!("0.0.0.0:{}", port);
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            running.store(false, Ordering::SeqCst);
            let msg = format!("Raw capture could not listen on {} - {}", addr, e);
            device_log::error(msg.clone());
            return Err(msg);
        }
    };

    // Non-blocking accept so the loop can notice a stop request rather than
    // blocking forever on a port nothing ever connects to.
    if let Err(e) = listener.set_nonblocking(true) {
        running.store(false, Ordering::SeqCst);
        return Err(format!("Could not configure the capture socket: {}", e));
    }

    device_log::info(format!(
        "Raw capture listening on {} - temporarily set the terminal's server port to {} to see exactly what it sends",
        addr, port
    ));

    std::thread::spawn(move || {
        while running.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    device_log::info(format!("Raw capture: TCP connection from {}", peer));

                    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
                    let mut buf = vec![0u8; 4096];
                    match stream.read(&mut buf) {
                        Ok(0) => device_log::warn(format!(
                            "Raw capture: {} connected then closed without sending anything",
                            peer
                        )),
                        Ok(n) => device_log::info(format!(
                            "Raw capture from {}: {}",
                            peer,
                            preview(&buf[..n])
                        )),
                        Err(e) => device_log::warn(format!(
                            "Raw capture: {} connected but sent nothing readable ({})",
                            peer, e
                        )),
                    }

                    // Answer so the device does not treat the probe as a hard failure
                    // and back off before we have learned anything.
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nOK\n");
                    let _ = stream.flush();
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(e) => {
                    device_log::warn(format!("Raw capture accept failed: {}", e));
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
        device_log::info("Raw capture listener closed");
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_keeps_protocol_text_readable() {
        let raw = b"GET /iclock/cdata?SN=ABC123 HTTP/1.1\r\nHost: 192.168.1.50\r\n\r\n";
        let out = preview(raw);
        assert!(out.contains("GET /iclock/cdata?SN=ABC123"));
        // Line breaks are shown as marks rather than wrapping the log line.
        assert!(!out.contains('\n'));
        assert!(out.contains("bytes"));
    }

    #[test]
    fn preview_marks_binary_without_corrupting_the_log() {
        let out = preview(&[0x00, 0x01, 0xff, b'A']);
        assert!(out.contains("...A") || out.contains("A "), "got: {}", out);
        assert!(out.contains("(4 bytes)"));
    }

    #[test]
    fn preview_truncates_a_large_upload() {
        let big = vec![b'x'; 900];
        let out = preview(&big);
        assert!(out.contains("(900 bytes total)"));
        assert!(out.len() < 500);
    }
}
