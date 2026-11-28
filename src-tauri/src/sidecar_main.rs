// Windows-only sidecar. Tries to load ZK C SDK dynamically; falls back to a mock if DLL not found.

use std::collections::HashMap;

/// Who is in each slot of the reader's template database.
///
/// The SDK stores a template under a slot number and reports that number on a match.
/// A full reload numbers people 1..n in load order, so a slot is not a member or
/// staff id: single adds, changes and deletions have to go through this map too, or
/// they land on whoever happens to hold the slot with that number and the next scan
/// checks in the wrong person.
#[derive(Default)]
struct Slots {
    by_slot: HashMap<u32, (String, u64)>,
    by_subject: HashMap<(String, u64), u32>,
    next: u32,
}

impl Slots {
    fn clear(&mut self) {
        *self = Slots::default();
    }

    /// The slot for this person: their existing one (true), or a fresh one (false).
    fn place(&mut self, kind: &str, id: u64) -> (u32, bool) {
        let key = (kind.to_string(), id);
        if let Some(slot) = self.by_subject.get(&key) {
            return (*slot, true);
        }
        self.next = self.next.max(self.by_slot.keys().copied().max().unwrap_or(0)) + 1;
        let slot = self.next;
        self.by_slot.insert(slot, key.clone());
        self.by_subject.insert(key, slot);
        (slot, false)
    }

    /// Forgets this person, returning the slot they held.
    fn remove(&mut self, kind: &str, id: u64) -> Option<u32> {
        let slot = self.by_subject.remove(&(kind.to_string(), id))?;
        self.by_slot.remove(&slot);
        Some(slot)
    }

    fn who(&self, slot: u32) -> Option<&(String, u64)> {
        self.by_slot.get(&slot)
    }

    fn len(&self) -> usize {
        self.by_slot.len()
    }
}

/// "member" unless a message says otherwise; older apps never sent a kind.
fn kind_of(v: &serde_json::Value) -> String {
    v.get("kind").and_then(|k| k.as_str()).unwrap_or("member").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_keep_their_slot_and_others_are_untouched() {
        let mut s = Slots::default();
        // A reload puts people in slots 1..n in load order.
        assert_eq!(s.place("member", 40), (1, false));
        assert_eq!(s.place("member", 2), (2, false));
        assert_eq!(s.place("staff", 2), (3, false), "staff 2 is not member 2");

        // Changing member 2's fingerprint reuses their slot, not slot 2's owner.
        assert_eq!(s.place("member", 2), (2, true));
        // A new person gets a slot nobody holds.
        assert_eq!(s.place("member", 999), (4, false));

        // Deleting member 40 frees slot 1 only.
        assert_eq!(s.remove("member", 40), Some(1));
        assert!(s.who(1).is_none(), "a scan in a freed slot matches nobody");
        assert_eq!(s.who(2), Some(&("member".to_string(), 2)));
        assert_eq!(s.who(3), Some(&("staff".to_string(), 2)));
        assert_eq!(s.remove("member", 40), None);

        // Slots are never reused for someone else.
        assert_eq!(s.place("member", 41), (5, false));
        assert_eq!(s.len(), 4);
    }

    #[test]
    fn a_message_without_a_kind_is_about_a_member() {
        assert_eq!(kind_of(&serde_json::json!({"id": 1})), "member");
        assert_eq!(kind_of(&serde_json::json!({"id": 1, "kind": "staff"})), "staff");
    }
}

#[cfg(windows)]
fn main() {
    use std::{ffi::c_void, io::{self, BufRead, Write}, time::{SystemTime, UNIX_EPOCH, Duration}};
    use base64::Engine;
    use libloading::Library;

    #[allow(non_camel_case_types)]
    type HANDLE = *mut c_void;

    type FnInit = unsafe extern "system" fn() -> i32;
    type FnTerminate = unsafe extern "system" fn() -> i32;
    type FnGetDeviceCount = unsafe extern "system" fn() -> i32;
    type FnOpenDevice = unsafe extern "system" fn(i32) -> HANDLE;
    type FnCloseDevice = unsafe extern "system" fn(HANDLE) -> i32;
    type FnDBInit = unsafe extern "system" fn() -> HANDLE;
    type FnDBFree = unsafe extern "system" fn(HANDLE) -> i32;
    type FnDBAdd = unsafe extern "system" fn(HANDLE, u32, *const u8, u32) -> i32;
    type FnDBDel = unsafe extern "system" fn(HANDLE, u32) -> i32;
    type FnDBClear = unsafe extern "system" fn(HANDLE) -> i32;
    type FnIdentify = unsafe extern "system" fn(HANDLE, *const u8, u32, *mut u32, *mut u32) -> i32;
    type FnAcquire = unsafe extern "system" fn(HANDLE, *mut u8, u32, *mut u8, *mut u32) -> i32;
    type FnGetParams = unsafe extern "system" fn(HANDLE, i32, *mut u8, *mut u32) -> i32;
    type FnDBMerge = unsafe extern "system" fn(HANDLE, *const u8, *const u8, *const u8, *mut u8, *mut u32) -> i32;

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    // Load the DLL only by absolute path. A bare name or a path relative to the
    // working directory lets Windows pick up a planted libzkfp.dll from wherever the
    // app happened to be started.
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = &exe_dir {
        // Bundled: this exe and fingerprint\ ship side by side in resources\.
        candidates.push(dir.join("fingerprint").join("libzkfp.dll"));
        candidates.push(dir.join("resources").join("fingerprint").join("libzkfp.dll"));
        // Development: running from src-tauri\target\debug.
        candidates.push(dir.join("..\\..\\resources\\fingerprint\\libzkfp.dll"));
    }
    // The ZKFinger driver installer puts a copy in System32.
    if let Some(root) = std::env::var_os("SystemRoot") {
        candidates.push(std::path::PathBuf::from(root).join("System32").join("libzkfp.dll"));
    }
    let mut lib: Result<Library, libloading::Error> = Err(libloading::Error::DlOpenUnknown);
    for candidate in candidates.iter().filter(|c| c.exists()) {
        lib = unsafe { Library::new(candidate) };
        if lib.is_ok() {
            break;
        }
    }
    if lib.is_err() {
        let _ = writeln!(stdout, "{}", serde_json::json!({"type":"error","message":"dll_not_found"}).to_string());
        return;
    }
    let lib = lib.unwrap();
    unsafe {
        use libloading::Symbol;
        let z_init: Symbol<FnInit> = lib.get(b"ZKFPM_Init\0").expect("ZKFPM_Init");
        let z_term: Symbol<FnTerminate> = lib.get(b"ZKFPM_Terminate\0").expect("ZKFPM_Terminate");
        let z_count: Symbol<FnGetDeviceCount> = lib.get(b"ZKFPM_GetDeviceCount\0").expect("ZKFPM_GetDeviceCount");
        let z_open: Symbol<FnOpenDevice> = lib.get(b"ZKFPM_OpenDevice\0").expect("ZKFPM_OpenDevice");
        let z_close: Symbol<FnCloseDevice> = lib.get(b"ZKFPM_CloseDevice\0").expect("ZKFPM_CloseDevice");
        let z_dbinit: Symbol<FnDBInit> = lib.get(b"ZKFPM_DBInit\0").expect("ZKFPM_DBInit");
        let z_dbfree: Symbol<FnDBFree> = lib.get(b"ZKFPM_DBFree\0").expect("ZKFPM_DBFree");
        let z_dbadd: Symbol<FnDBAdd> = lib.get(b"ZKFPM_DBAdd\0").expect("ZKFPM_DBAdd");
        let z_dbdel: Symbol<FnDBDel> = lib.get(b"ZKFPM_DBDel\0").expect("ZKFPM_DBDel");
        let z_dbclear: Symbol<FnDBClear> = lib.get(b"ZKFPM_DBClear\0").expect("ZKFPM_DBClear");
        let z_ident: Symbol<FnIdentify> = lib.get(b"ZKFPM_DBIdentify\0").expect("ZKFPM_DBIdentify");
        let z_acq: Symbol<FnAcquire> = lib.get(b"ZKFPM_AcquireFingerprint\0").expect("ZKFPM_AcquireFingerprint");
        let z_getp: Symbol<FnGetParams> = lib.get(b"ZKFPM_GetParameters\0").expect("ZKFPM_GetParameters");
        let z_merge: Symbol<FnDBMerge> = lib.get(b"ZKFPM_DBMerge\0").expect("ZKFPM_DBMerge");

        if z_init() != 0 {
            let _ = writeln!(stdout, "{}", serde_json::json!({"type":"error","message":"Failed to initialize fingerprint SDK. Please check if the scanner is connected."}).to_string());
            return;
        }
        
        // Check for device initially and potentially retry
        let mut device_check_attempts = 0;
        let max_initial_attempts = 3;
        
        loop {
            let n = z_count();
            if n > 0 {
                // Device found, proceed
                break;
            }
            
            device_check_attempts += 1;
            if device_check_attempts >= max_initial_attempts {
                // After initial attempts, enter retry mode
                let _ = writeln!(stdout, "{}", serde_json::json!({
                    "type": "no_device",
                    "message": "No fingerprint scanner detected. Please connect your scanner and use the retry button.",
                    "retryable": true
                }).to_string());
                
                // Continue to main loop which will handle retry commands
                break;
            } else {
                let _ = writeln!(stdout, "{}", serde_json::json!({
                    "type": "checking_device",
                    "message": format!("Checking for device... (attempt {}/{})", device_check_attempts, max_initial_attempts)
                }).to_string());
                std::thread::sleep(Duration::from_millis(1000));
            }
        }
        
        // Initialize device variables (may be None if no device initially)
        let mut dev_opt: Option<HANDLE> = None;
        let mut db_opt: Option<HANDLE> = None;
        let mut width = 0i32;
        let mut height = 0i32;
        let mut img_size = 0u32;
        let mut fp_image = vec![0u8; 1]; // Will be resized when device is found
        let mut fp_template = vec![0u8; 2048];
        let mut tpl_len: u32 = 2048;
        let mut device_ready = false;
        
        // Try to initialize device if found
        let n = z_count();
        if n > 0 {
            let dev = z_open(0);
            let db = z_dbinit();
            
            // Get image size
            let mut wbuf = [0u8; 4];
            let mut l = 4u32;
            let _ = z_getp(dev, 1, wbuf.as_mut_ptr(), &mut l as *mut u32);
            width = i32::from_le_bytes(wbuf);
            let mut hbuf = [0u8; 4];
            let mut l2 = 4u32;
            let _ = z_getp(dev, 2, hbuf.as_mut_ptr(), &mut l2 as *mut u32);
            height = i32::from_le_bytes(hbuf);
            img_size = (width.max(0) as u32) * (height.max(0) as u32);
            fp_image = vec![0u8; img_size as usize];
            
            dev_opt = Some(dev);
            db_opt = Some(db);
            device_ready = true;
            
            let _ = writeln!(stdout, "{}", serde_json::json!({"type":"ready","mode":"native","width":width,"height":height}).to_string());
        }

        // Keep a count of loaded templates for health reporting
        let mut loaded_templates: usize = 0;
        // Who holds each slot of the template database (see Slots)
        let mut slots = Slots::default();

        // Scanning control state
        let mut scanning_enabled = false;
        // Simple rate limiter for nomatch emissions (ms)
        let mut last_nomatch_ms: u128 = 0;

        // Spawn a background thread to read stdin lines into a channel
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in stdin.lock().lines() {
                if let Ok(line) = line { let _ = tx.send(line); } else { break; }
            }
        });

        // Main loop: process commands (non-blocking) then capture+identify periodically
        'outer: loop {
            // Drain command queue
            loop {
                match rx.try_recv() {
                    Ok(line) => {
                        if line.trim().is_empty() { continue; }
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                        match v.get("type").and_then(|t| t.as_str()) {
                            Some("start") => {
                                scanning_enabled = true;
                                let _ = writeln!(stdout, "{}", serde_json::json!({"type":"scanning_changed","scanning":true}).to_string());
                                let _ = writeln!(stdout, "{}", serde_json::json!({"type":"progress","stage":"waiting","progress":0.0}).to_string());
                            }
                            Some("stop") => { 
                                scanning_enabled = false; 
                                let _ = writeln!(stdout, "{}", serde_json::json!({"type":"scanning_changed","scanning":false}).to_string());
                            }
                            Some("retry_device") => {
                                let _ = writeln!(stdout, "{}", serde_json::json!({"type":"checking_device","message":"Checking for device..."}).to_string());
                                
                                let n = z_count();
                                if n > 0 && !device_ready {
                                    // Device found! Initialize it
                                    let dev = z_open(0);
                                    let db = z_dbinit();
                                    
                                    // Get image size
                                    let mut wbuf = [0u8; 4];
                                    let mut l = 4u32;
                                    let _ = z_getp(dev, 1, wbuf.as_mut_ptr(), &mut l as *mut u32);
                                    width = i32::from_le_bytes(wbuf);
                                    let mut hbuf = [0u8; 4];
                                    let mut l2 = 4u32;
                                    let _ = z_getp(dev, 2, hbuf.as_mut_ptr(), &mut l2 as *mut u32);
                                    height = i32::from_le_bytes(hbuf);
                                    img_size = (width.max(0) as u32) * (height.max(0) as u32);
                                    fp_image = vec![0u8; img_size as usize];
                                    
                                    dev_opt = Some(dev);
                                    db_opt = Some(db);
                                    device_ready = true;
                                    
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"ready","mode":"native","width":width,"height":height}).to_string());
                                } else if n <= 0 {
                                    let _ = writeln!(stdout, "{}", serde_json::json!({
                                        "type": "no_device",
                                        "message": "No fingerprint scanner detected. Please connect your scanner and try again.",
                                        "retryable": true
                                    }).to_string());
                                }
                            }
                            Some("health") => {
                                let _ = writeln!(stdout, "{}", serde_json::json!({
                                    "type":"health",
                                    "ok": device_ready,
                                    "mode": if device_ready { "native" } else { "no_device" },
                                    "width": width,
                                    "height": height,
                                    "templates": loaded_templates,
                                    "scanning": scanning_enabled
                                }).to_string());
                            }
                            Some("reload") => {
                                if let Some(db) = db_opt {
                                    let _ = z_dbclear(db);
                                    slots.clear();
                                    if let Some(items) = v.get("items").and_then(|i| i.as_array()) {
                                        for it in items.iter() {
                                            let kind = kind_of(it);
                                            let external_id = it.get("id")
                                                .and_then(|id| id.as_u64().or_else(|| id.as_i64().map(|i| i as u64)))
                                                .unwrap_or(0);
                                            if let Some(b64s) = it.get("template").and_then(|t| t.as_str()) {
                                                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64s) {
                                                    let (slot, _) = slots.place(&kind, external_id);
                                                    if z_dbadd(db, slot, bytes.as_ptr(), bytes.len() as u32) != 0 {
                                                        slots.remove(&kind, external_id);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    loaded_templates = slots.len();
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"reloaded","loaded_count":loaded_templates}).to_string());
                                } else {
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"error","message":"Device not ready for template loading"}).to_string());
                                }
                            }
                            // Add and update are one operation: a person keeps their slot
                            // when their fingerprint changes, and gets a free one when new.
                            Some(op @ ("add_template" | "update_template")) => {
                                if let Some(db) = db_opt {
                                    let kind = kind_of(&v);
                                    if let (Some(id_u64), Some(b64s)) = (
                                        v.get("id").and_then(|x| x.as_u64()),
                                        v.get("template").and_then(|t| t.as_str()),
                                    ) {
                                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64s) {
                                            let (slot, existed) = slots.place(&kind, id_u64);
                                            if existed {
                                                let _ = z_dbdel(db, slot);
                                            }
                                            let result = z_dbadd(db, slot, bytes.as_ptr(), bytes.len() as u32);
                                            if result == 0 {
                                                let done = if op == "add_template" { "template_added" } else { "template_updated" };
                                                let _ = writeln!(stdout, "{}", serde_json::json!({"type": done, "kind": kind, "id": id_u64}).to_string());
                                            } else {
                                                // Nothing usable is in the slot now: forget it rather than match it.
                                                slots.remove(&kind, id_u64);
                                                let _ = writeln!(stdout, "{}", serde_json::json!({"type":"error","message":"Failed to store template"}).to_string());
                                            }
                                            loaded_templates = slots.len();
                                        }
                                    }
                                } else {
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"error","message":"Device not ready for template loading"}).to_string());
                                }
                            }
                            Some("delete") => {
                                if let Some(db) = db_opt {
                                    if let Some(id) = v.get("id").and_then(|x| x.as_u64()) {
                                        if let Some(slot) = slots.remove(&kind_of(&v), id) {
                                            let _ = z_dbdel(db, slot);
                                        }
                                        loaded_templates = slots.len();
                                    }
                                }
                            }
                            Some("clear") => {
                                if let Some(db) = db_opt {
                                    let _ = z_dbclear(db);
                                    slots.clear();
                                    loaded_templates = 0;
                                }
                            }
                            Some("enroll") => {
                                if let (Some(dev), Some(db)) = (dev_opt, db_opt) {
                                    // Temporarily pause background scanning to avoid competing acquisitions
                                    let was_scanning = scanning_enabled;
                                    scanning_enabled = false;
                                    let id = v.get("id").and_then(|x| x.as_u64()).unwrap_or(0);

                                    // Helper closure to capture one sample with timeout
                                    let mut capture_one = |step: u32, buf: &mut [u8], len: &mut u32| -> bool {
                                        let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_progress","step": step, "total":3, "id": id}).to_string());
                                        let start = std::time::Instant::now();
                                        loop {
                                            *len = 2048;
                                            let ret = z_acq(dev, fp_image.as_mut_ptr(), img_size, buf.as_mut_ptr(), len as *mut u32);
                                            if ret == 0 && *len > 0 { return true; }
                                            if start.elapsed() > Duration::from_secs(15) { return false; }
                                            // Gentle poll while waiting for finger
                                            let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_progress","step": step, "total":3, "id": id}).to_string());
                                            std::thread::sleep(Duration::from_millis(120));
                                        }
                                    };

                                    // capture 3 samples, each with timeout
                                    let mut s1 = vec![0u8; 2048]; let mut l1: u32 = 2048;
                                    let mut s2 = vec![0u8; 2048]; let mut l2m: u32 = 2048;
                                    let mut s3 = vec![0u8; 2048]; let mut l3: u32 = 2048;
                                    let ok1 = capture_one(1, &mut s1, &mut l1);
                                    if !ok1 { let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_error","message":"timeout_step1","id": id}).to_string()); scanning_enabled = was_scanning; continue; }
                                    
                                    let ok2 = capture_one(2, &mut s2, &mut l2m);
                                    if !ok2 { let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_error","message":"timeout_step2","id": id}).to_string()); scanning_enabled = was_scanning; continue; }
                                    
                                    let ok3 = capture_one(3, &mut s3, &mut l3);
                                    if !ok3 { let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_error","message":"timeout_step3","id": id}).to_string()); scanning_enabled = was_scanning; continue; }

                                    // Merge samples to registration template
                                    let mut reg = vec![0u8; 2048]; let mut rlen: u32 = 2048;
                                    let merge_result = z_merge(db, s1.as_ptr(), s2.as_ptr(), s3.as_ptr(), reg.as_mut_ptr(), &mut rlen);
                                    
                                    if merge_result == 0 && rlen > 0 {
                                        let tpl_b64 = base64::engine::general_purpose::STANDARD.encode(&reg[..rlen as usize]);
                                        let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_result","id": id, "template": tpl_b64, "quality": 85}).to_string());
                                    } else {
                                        let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_error","message":"Enrollment failed. Please ensure you use the same finger for all scans.","id": id}).to_string());
                                    }
                                    // restore previous scanning state
                                    scanning_enabled = was_scanning;
                                } else {
                                    let id = v.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"enroll_error","message":"Device not ready for enrollment","id": id}).to_string());
                                }
                            }
                            _ => {}
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => { break; }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { /* keep running, just no more commands */ break; }
                }
            }

            if scanning_enabled && device_ready {
                if let (Some(dev), Some(db)) = (dev_opt, db_opt) {
                    // Emit waiting progress periodically
                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"progress","stage":"waiting","progress":0.1}).to_string());

                    // Capture one frame and try identify
                    tpl_len = 2048;
                    let ret = z_acq(dev, fp_image.as_mut_ptr(), img_size, fp_template.as_mut_ptr(), &mut tpl_len);
                    if ret == 0 && tpl_len > 0 {
                        let _ = writeln!(stdout, "{}", serde_json::json!({"type":"progress","stage":"capturing","progress":0.5}).to_string());
                        let mut fid: u32 = 0; let mut score: u32 = 0;
                        let _ = writeln!(stdout, "{}", serde_json::json!({"type":"progress","stage":"identifying","progress":0.8}).to_string());
                        
                        let ident_result = z_ident(db, fp_template.as_ptr(), tpl_len, &mut fid as *mut u32, &mut score as *mut u32);
                        
                        if ident_result == 0 && fid != 0 {
                            let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
                            match slots.who(fid) {
                                Some((kind, external_id)) => {
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"match","kind": kind, "id": external_id, "score": score, "ts": ts}).to_string());
                                }
                                // A slot nobody holds: checking in a guess would be worse than nothing.
                                None => {
                                    let _ = writeln!(stdout, "{}", serde_json::json!({"type":"nomatch"}).to_string());
                                }
                            }
                        } else {
                            let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
                            if now_ms.saturating_sub(last_nomatch_ms) >= 2000 {
                                last_nomatch_ms = now_ms;
                                let _ = writeln!(stdout, "{}", serde_json::json!({"type":"nomatch"}).to_string());
                            }
                        }
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(120));
        }

        if let Some(db) = db_opt {
            let _ = z_dbfree(db);
        }
        if let Some(dev) = dev_opt {
            let _ = z_close(dev);
        }
        let _ = z_term();
    }
}

#[cfg(not(windows))]
fn main() {}


