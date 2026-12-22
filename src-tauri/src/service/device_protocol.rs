//! ZKTeco PUSH / ADMS wire format.
//!
//! The terminal is the HTTP *client*: it dials in to the server this app hosts,
//! uploads scans, and polls for commands. That inversion is what makes the protocol
//! survive NAT and keeps scans buffered on the device while this computer is off.
//!
//! Endpoints the terminal uses:
//!   GET  /iclock/cdata?SN=..&options=all   handshake; we answer with the option block
//!   POST /iclock/cdata?SN=..&table=ATTLOG  attendance records
//!   POST /iclock/cdata?SN=..&table=OPERLOG operation log, incl. enrolment results
//!   GET  /iclock/getrequest?SN=..          poll for queued commands
//!   POST /iclock/devicecmd?SN=..           command results
//!
//! Everything here is pure string handling so the formats can be tested without a
//! device. Field names follow the classic PUSH spec; they are centralised in this
//! module so a firmware that spells one differently is a one-line change.

use chrono::{DateTime, Datelike, Utc};

/// Seconds the terminal waits between asking for queued commands.
pub const COMMAND_POLL_SECONDS: u32 = 2;

/// Biometric types accepted by ENROLL_BIO.
pub const BIO_TYPE_FINGERPRINT: u8 = 1;
pub const BIO_TYPE_VISIBLE_FACE: u8 = 9;

/// Builds the handshake body returned for `GET /iclock/cdata?options=all`.
///
/// `TransFlag` is what actually subscribes us to the data we care about; without
/// it the terminal happily connects and then tells us nothing.
pub fn handshake_body(serial: &str, timezone_hours: i32, attlog_stamp: &str, oplog_stamp: &str) -> String {
    format!(
        "GET OPTION FROM: {sn}\r\n\
         Stamp={stamp}\r\n\
         OpStamp={opstamp}\r\n\
         ErrorDelay=30\r\n\
         Delay={delay}\r\n\
         TransTimes=00:00;14:00\r\n\
         TransInterval=1\r\n\
         TransFlag=TransData AttLog OpLog AttPhoto EnrollUser ChgUser EnrollFP ChgFP UserPic FACE BioPhoto\r\n\
         TimeZone={tz}\r\n\
         Realtime=1\r\n\
         Encrypt=0\r\n\
         ServerVer=2.4.1\r\n",
        sn = serial,
        stamp = attlog_stamp,
        opstamp = oplog_stamp,
        tz = timezone_hours,
        // Seconds between command polls. This is the latency a member sees between
        // staff pressing Enroll and the terminal lighting up, and between pressing
        // Open Gate and the lock releasing, so it is kept short. The cost is a few
        // extra HTTP GETs a minute, which is nothing for the device or the PC.
        delay = COMMAND_POLL_SECONDS,
    )
}

/// Wraps a command body in the `C:<id>:<body>` envelope the terminal expects.
pub fn wrap_command(id: i64, body: &str) -> String {
    format!("C:{}:{}", id, body)
}

/// `DATA UPDATE USERINFO` — creates the user if absent, updates it if present.
///
/// `valid_to` is the fail-safe half of the access model: the terminal refuses the
/// user after this date using its own clock, with no further contact from this app.
/// A `None` window means "no expiry", which is the normal case for staff.
pub fn user_upsert(
    pin: &str,
    name: &str,
    enabled: bool,
    valid_from: Option<DateTime<Utc>>,
    valid_to: Option<DateTime<Utc>>,
    card: Option<&str>,
    password: Option<&str>,
) -> String {
    // The classic documented field set, sent in full and in order.
    //
    // Firmware validates this record strictly: a BioFace D1 rejected it with -629
    // when `Passwd`/`Card` were omitted, a non-standard `Enable` field was added, and
    // a 1970 validity window was used. Every field below is part of the documented
    // USERINFO record, and the optional ones are always present even when empty —
    // omitting them is what the device objected to.
    let mut fields = vec![
        format!("PIN={}", pin),
        format!("Name={}", sanitize(name)),
        // Ordinary user, never an administrator: an enrolled member must not be able
        // to walk up and reconfigure the terminal.
        "Pri=0".to_string(),
        format!(
            "Passwd={}",
            password
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(sanitize)
                .unwrap_or_default()
        ),
        format!(
            "Card={}",
            card.map(str::trim)
                .filter(|v| !v.is_empty())
                .map(sanitize)
                .unwrap_or_default()
        ),
        "Grp=1".to_string(),
        "TZ=".to_string(),
        // -1 accepts whichever enrolled method the member presents, which is the
        // point of holding several.
        "Verify=-1".to_string(),
    ];

    // Access is expressed purely as a validity window, which is the documented
    // mechanism and the one the terminal enforces on its own clock. A blocked member
    // gets a window that closed in the past rather than an `Enable` flag the firmware
    // may not recognise.
    if enabled {
        if let Some(from) = valid_from {
            fields.push(format!("StartTime={}", yyyymmdd(from)));
        }
        if let Some(to) = valid_to {
            fields.push(format!("EndTime={}", yyyymmdd(to)));
        }
    } else {
        // A plausible, in-range date the firmware will accept, rather than an epoch
        // value some devices reject outright.
        fields.push("StartTime=20000101".to_string());
        fields.push("EndTime=20000102".to_string());
    }

    format!("DATA UPDATE USERINFO {}", fields.join("\t"))
}

pub fn user_delete(pin: &str) -> String {
    format!("DATA DELETE USERINFO PIN={}", pin)
}

// --- Security PUSH protocol v3.1.x (DeviceType=acc) ---
//
// Access-control firmware speaks a different dialect from the time-attendance
// devices the commands above target: the table is `user`, not `USERINFO`, and the
// key field is `Pin`, not `PIN`. A BioFace D1 running PushVersion 3.1.2S rejects
// every `DATA … USERINFO` command with -629 while accepting `SET OPTION` and
// `ENROLL_BIO` — the giveaway that the envelope is fine and only the table
// vocabulary is wrong.

/// `DATA UPDATE user` — creates or updates a user on an access-control terminal.
pub fn ac_user_upsert(
    pin: &str,
    name: &str,
    enabled: bool,
    valid_from: Option<DateTime<Utc>>,
    valid_to: Option<DateTime<Utc>>,
    card: Option<&str>,
    password: Option<&str>,
) -> String {
    let mut fields = vec![
        format!("Pin={}", pin),
        format!("Name={}", sanitize(name)),
        format!(
            "Password={}",
            password
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(sanitize)
                .unwrap_or_default()
        ),
        format!(
            "CardNo={}",
            card.map(str::trim)
                .filter(|v| !v.is_empty())
                .map(sanitize)
                .unwrap_or_default()
        ),
        "Group=1".to_string(),
        // Ordinary user, never an administrator.
        "Privilege=0".to_string(),
    ];

    // Access is a validity window the terminal enforces on its own clock.
    let (start, end) = access_window(enabled, valid_from, valid_to);
    fields.push(format!("StartTime={}", start));
    fields.push(format!("EndTime={}", end));
    format!("DATA UPDATE user {}", fields.join("\t"))
}

/// The `StartTime`/`EndTime` pair for a given access decision.
///
/// Split out from [`ac_user_upsert`] so the app can show an operator the exact
/// window it sent. This firmware only volunteers its own rows when a record is
/// edited *on the terminal*, so for anyone enrolled from the app there is nothing
/// to read back — and a screen that guessed the dates separately would eventually
/// disagree with the wire for no good reason.
pub fn access_window(
    enabled: bool,
    valid_from: Option<DateTime<Utc>>,
    valid_to: Option<DateTime<Utc>>,
) -> (String, String) {
    match (enabled, valid_to) {
        // Open-ended access — both ends unlimited, the normal case for staff.
        (true, None) => ("0".to_string(), "0".to_string()),
        // A real expiry, so the start must be a real date too. Both ends must be the
        // same kind of value: `StartTime=0` alongside a real `EndTime` produces a
        // window the device cannot make sense of, and it refuses the scan with
        // "invalid period" even though the person is well inside their subscription.
        // Absent an explicit start, a date comfortably in the past keeps the window
        // open from the member's point of view without leaving it malformed.
        (true, Some(to)) => (
            valid_from.map(yyyymmdd).unwrap_or_else(|| "20200101".to_string()),
            yyyymmdd(to),
        ),
        // Blocked: a window that closed years ago.
        (false, _) => ("20000101".to_string(), "20000102".to_string()),
    }
}
pub fn ac_user_delete(pin: &str) -> String {
    format!("DATA DELETE user Pin={}", pin)
}

pub fn ac_query_users() -> String {
    "DATA QUERY user".to_string()
}

/// `CHECK` — asks the terminal to re-send the data it holds.
///
/// This firmware volunteers its user rows only when something changes *on the
/// device itself*, and refuses `DATA QUERY user` with -629. `CHECK` is the
/// documented way to ask for a full re-sync, and is what makes reading the
/// roster back possible at all on this hardware.
pub fn request_resync() -> String {
    "CHECK".to_string()
}

/// One biometric template the terminal uploaded after an enrolment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BioDataUpload {
    pub pin: String,
    /// 9 = visible face, 1 = fingerprint.
    pub bio_type: u8,
    /// Finger slot, 0 for face.
    pub index: i64,
    /// The template itself, base64 as the device sent it.
    pub template: String,
    pub major_ver: String,
    pub minor_ver: String,
}

/// `DATA UPDATE biodata` — writes a captured template back onto the terminal.
///
/// This is the half that makes enrolment stick. `ENROLL_BIO` captures and uploads,
/// but the device keeps nothing: it treats the server as the master copy and waits
/// to be given the template back. Skip this and the user exists on the device with
/// zero faces and zero fingerprints.
pub fn biodata_upsert(upload: &BioDataUpload) -> String {
    let mut fields = vec![
        format!("Pin={}", upload.pin),
        format!("No={}", upload.index),
        "Index=0".to_string(),
        "Valid=1".to_string(),
        "Duress=0".to_string(),
        format!("Type={}", upload.bio_type),
    ];

    // Echo the version fields only when the device supplied them.
    //
    // Face uploads carry MAJOR_VER/MINOR_VER; fingerprint uploads on this firmware
    // carry neither. Inventing `MajorVer=0` for those got the write-back rejected
    // with -30 — the device would rather be told nothing than be told zero.
    if !upload.major_ver.is_empty() {
        fields.push(format!("MajorVer={}", upload.major_ver));
    }
    if !upload.minor_ver.is_empty() {
        fields.push(format!("MinorVer={}", upload.minor_ver));
    }

    fields.push("Format=0".to_string());
    fields.push(format!("Tmp={}", upload.template));

    format!("DATA UPDATE biodata {}", fields.join("\t"))
}

/// `DATA UPDATE userauthorize` — grants a user a door and a time rule.
///
/// Creating the user is not enough on access-control firmware. Entry is governed by
/// a separate authorisation record naming which door and which of the terminal's
/// numbered Time Rules apply; without one the person is recognised and then refused
/// with "invalid time period", which reads like a date problem but is not.
///
/// Time rule 1 is conventionally the built-in always-open period.
pub fn ac_user_authorize(pin: &str, timezone_id: u8, door_id: u8) -> String {
    format!(
        "DATA UPDATE userauthorize Pin={}\tAuthorizeTimezoneId={}\tAuthorizeDoorId={}",
        pin, timezone_id, door_id
    )
}

/// `DATA DELETE userauthorize` — removes every door/time-rule grant a user holds.
///
/// `DATA UPDATE userauthorize` adds a grant rather than replacing the user's existing
/// one, and the terminal admits anyone matching *any* grant. Without clearing first, a
/// member moved from the always-open rule 1 to an off-peak rule keeps rule 1 and is let
/// in at every hour. Sent immediately before each authorisation.
pub fn ac_user_unauthorize(pin: &str) -> String {
    format!("DATA DELETE userauthorize Pin={}", pin)
}

/// Day columns of the `timezone` table, Sunday first, as the terminal names them.
const TZ_DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// One time range of a Time Rule as the terminal stores it: the start and end as
/// `HHMM` numbers packed into one integer, start in the high 16 bits. 0 (00:00-00:00)
/// is an unused range.
pub fn tz_range_value(start_min: u16, end_min: u16) -> u32 {
    let hhmm = |m: u16| u32::from(m / 60) * 100 + u32::from(m % 60);
    (hhmm(start_min) << 16) | hhmm(end_min)
}

/// `DATA UPDATE timezone` — writes one of the terminal's numbered Time Rules.
///
/// `week` is Sunday first; each day has up to three `(start, end)` ranges in minutes
/// after midnight, and an empty day admits nobody. Holiday columns are left at 0: the
/// app defines no holidays on the terminal, so they never apply.
pub fn ac_timezone_upsert(timezone_id: u8, week: &[Vec<(u16, u16)>; 7]) -> String {
    let mut fields = vec![format!("TimezoneId={}", timezone_id)];
    for (day, ranges) in TZ_DAYS.iter().zip(week.iter()) {
        for slot in 0..3 {
            let value = ranges.get(slot).map(|&(s, e)| tz_range_value(s, e)).unwrap_or(0);
            fields.push(format!("{}Time{}={}", day, slot + 1, value));
        }
    }
    for hol in 1..=3 {
        for slot in 1..=3 {
            fields.push(format!("Hol{}Time{}=0", hol, slot));
        }
    }
    format!("DATA UPDATE timezone {}", fields.join("\t"))
}

/// A real-time access event from an access-control terminal (`table=rtlog`).
///
/// This firmware reports scans here rather than as ATTLOG records, so this is where
/// attendance actually comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtLogEvent {
    pub pin: String,
    pub time: String,
    pub event: i64,
    pub verify_type: String,
}

/// Event code for a successful verification at the reader.
pub const RTLOG_EVENT_GRANTED: i64 = 0;
pub const RTLOG_EVENT_VERIFIED: i64 = 3;
/// Refused because the user has no valid time rule — the failure that looks like an
/// expiry problem but is really a missing door authorisation.
pub const RTLOG_EVENT_INVALID_TIMEZONE: i64 = 23;

impl RtLogEvent {
    /// True when the person was actually let through.
    ///
    /// Only these become attendance. Recording a refused scan as a visit would
    /// credit a member for a day they never got in.
    pub fn is_granted(&self) -> bool {
        matches!(self.event, RTLOG_EVENT_GRANTED | RTLOG_EVENT_VERIFIED)
    }

    /// Identifies one scan, so a repeat delivery does not double-record it.
    pub fn log_key(&self, serial: &str) -> String {
        format!("{}|{}|{}", serial, self.pin, self.time)
    }
}

/// Parses an `rtlog` upload: one event per line, tab-separated `key=value`.
pub fn parse_rtlog(body: &str) -> Vec<RtLogEvent> {
    body.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let field = |key: &str| -> Option<String> {
                line.split('\t')
                    .filter_map(|p| p.split_once('='))
                    .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                    .map(|(_, v)| v.trim().to_string())
            };

            // Events with no PIN are door sensors, tampers and similar housekeeping,
            // not somebody presenting themselves.
            let pin = field("pin").filter(|p| !p.is_empty() && p != "0")?;
            Some(RtLogEvent {
                time: field("time").unwrap_or_default(),
                event: field("event").and_then(|v| v.parse().ok()).unwrap_or(-1),
                verify_type: field("verifytype").unwrap_or_default(),
                pin,
            })
        })
        .collect()
}

/// Reads `~ZKFPVersion` out of the registry payload.
///
/// Fingerprint uploads arrive without version fields, but the write-back needs
/// one. Rather than guess, take the template version the device announced about
/// itself when it registered.
pub fn parse_zkfp_version(registry_body: &str) -> Option<String> {
    registry_body
        .split([',', '\n', '\r'])
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.trim().trim_start_matches('~').eq_ignore_ascii_case("ZKFPVersion"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty() && v != "0")
}

/// Parses a `tablename=user` upload — the device reporting a user it holds.
///
/// The terminal volunteers these, which makes them a reliable read-back even though
/// `DATA QUERY user` is refused by this firmware.
pub fn parse_table_user(body: &str) -> Vec<Vec<(String, String)>> {
    parse_table_rows(body, "user")
}

/// Parses rows of any table upload, each line optionally prefixed with the table name
/// (`biodata Pin=1\tNo=0\tType=9...`).
pub fn parse_table_rows(body: &str, table: &str) -> Vec<Vec<(String, String)>> {
    body.lines()
        .filter_map(|line| {
            let line = line.trim();
            let body = if line.len() >= table.len()
                && line.is_char_boundary(table.len())
                && line[..table.len()].eq_ignore_ascii_case(table)
            {
                line[table.len()..].trim_start()
            } else {
                line
            };
            let fields: Vec<(String, String)> = body
                .split('\t')
                .filter_map(|p| p.split_once('='))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect();
            if fields.is_empty() {
                None
            } else {
                Some(fields)
            }
        })
        .collect()
}

/// Parses a `type=BioData` upload.
///
/// This is how an enrolment actually completes: the terminal captures the face or
/// finger and posts the template back. Missing it leaves the credential stuck on
/// "waiting at terminal" even though the device confirmed success.
pub fn parse_biodata(body: &str) -> Option<BioDataUpload> {
    let field = |key: &str| -> Option<String> {
        body.split(['\t', '\n', '\r'])
            .filter_map(|part| part.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim().to_string())
    };

    let pin = field("PIN").filter(|p| !p.is_empty())?;
    Some(BioDataUpload {
        bio_type: field("TYPE").and_then(|v| v.parse().ok()).unwrap_or(BIO_TYPE_VISIBLE_FACE),
        index: field("NO").and_then(|v| v.parse().ok()).unwrap_or(0),
        template: field("TMP").unwrap_or_default(),
        major_ver: field("MAJOR_VER").unwrap_or_default(),
        minor_ver: field("MINOR_VER").unwrap_or_default(),
        pin,
    })
}

/// `ENROLL_BIO` — puts the terminal into enrolment mode for one user.
///
/// This is what lets registration start in the app: the member's record is pushed
/// first, then this command lights up the terminal so they can present their face.
pub fn enroll_bio(pin: &str, bio_type: u8, retry: u8, overwrite: bool) -> String {
    enroll_bio_indexed(pin, bio_type, 0, retry, overwrite)
}

/// `ENROLL_BIO` for a specific instance, so several fingers can be enrolled for one
/// user. `NO` selects the finger (0-9); it is ignored for face.
pub fn enroll_bio_indexed(
    pin: &str,
    bio_type: u8,
    index: u8,
    retry: u8,
    overwrite: bool,
) -> String {
    format!(
        "ENROLL_BIO TYPE={}\tNO={}\tPIN={}\tRETRY={}\tOVERWRITE={}\tMODE=0",
        bio_type,
        index.min(9),
        pin,
        retry,
        if overwrite { 1 } else { 0 }
    )
}

/// The access methods a member can hold on the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessMethod {
    Face,
    Finger,
    Card,
    Password,
}

impl AccessMethod {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "face" => Some(AccessMethod::Face),
            "finger" | "fingerprint" => Some(AccessMethod::Finger),
            "card" | "rfid" => Some(AccessMethod::Card),
            "password" | "pin" => Some(AccessMethod::Password),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AccessMethod::Face => "face",
            AccessMethod::Finger => "finger",
            AccessMethod::Card => "card",
            AccessMethod::Password => "password",
        }
    }

    /// True when the member must present themselves at the terminal.
    ///
    /// Card and password are values the app pushes on the user record, so they need
    /// no terminal visit — which also makes them the only methods that can be granted
    /// while the device is offline.
    pub fn is_captured_at_terminal(self) -> bool {
        matches!(self, AccessMethod::Face | AccessMethod::Finger)
    }

    pub fn bio_type(self) -> Option<u8> {
        match self {
            AccessMethod::Face => Some(BIO_TYPE_VISIBLE_FACE),
            AccessMethod::Finger => Some(BIO_TYPE_FINGERPRINT),
            _ => None,
        }
    }
}

/// Asks the terminal to report the users it actually holds.
///
/// One-way pushes cannot detect drift: a command lost while the device was rebooting
/// leaves the two sides disagreeing forever, with nothing to notice. This is the
/// read-back half that makes reconciliation authoritative.
pub fn query_userinfo_all() -> String {
    "DATA QUERY USERINFO".to_string()
}

/// Parses a USERINFO record the terminal reports back, into its field pairs.
pub fn parse_userinfo_line(line: &str) -> Option<Vec<(String, String)>> {
    let line = line.trim();
    let body = line.strip_prefix("USER").map(|r| r.trim_start()).unwrap_or(line);
    let mut fields = Vec::new();
    for part in body.split('\t') {
        let mut kv = part.splitn(2, '=');
        if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
            fields.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    if fields.is_empty() {
        None
    } else {
        Some(fields)
    }
}

/// `ENROLL_BIO` carrying a base64 photo, so a face can be registered without the
/// member standing at the terminal. Supported on firmware v4.8 and later.
pub fn enroll_bio_photo(pin: &str, photo_base64: &str) -> String {
    format!(
        "ENROLL_BIO TYPE={}\tNO=0\tPIN={}\tRETRY=1\tOVERWRITE=1\tMODE=0\tBIOPHOTO={}",
        BIO_TYPE_VISIBLE_FACE, pin, photo_base64
    )
}

/// `CONTROL DEVICE` output control, as `AA BB CC DD` hex pairs:
/// AA=01 output control, BB=door number, CC=01 lock, DD=duration in seconds.
pub fn door_unlock(door_no: u8, seconds: u8) -> String {
    // Hex pairs, not decimal: the duration byte runs 01-FF.
    format!("CONTROL DEVICE 01{:02x}01{:02x}", door_no, seconds.clamp(1, 254))
}

/// Pushes this computer's clock to the terminal. The device enforces validity windows
/// against its own RTC, so drift there silently admits expired members or locks out
/// paying ones.
/// The terminal keeps wall-clock time and enforces validity windows against it, so
/// it must be given *local* time. Sending UTC leaves its clock wrong by the timezone
/// offset, which silently shifts every expiry and every attendance timestamp.
pub fn set_time_local(now: chrono::NaiveDateTime) -> String {
    format!("SET OPTION DateTime={}", now.format("%Y-%m-%d %H:%M:%S"))
}

/// One attendance record uploaded by the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttLogRecord {
    pub pin: String,
    /// Device-local wall clock, exactly as the terminal reported it.
    pub timestamp: String,
    pub status: String,
    pub verify_mode: String,
}

impl AttLogRecord {
    /// Stable identity for one scan, used to make replayed buffers idempotent.
    ///
    /// A terminal that was offline re-uploads its whole buffer on reconnect; without
    /// this the same scan would insert a second attendance row every time.
    pub fn log_key(&self, serial: &str) -> String {
        format!("{}|{}|{}", serial, self.pin, self.timestamp)
    }
}

/// Parses an ATTLOG upload body: one record per line, tab-separated,
/// `PIN \t YYYY-MM-DD HH:MM:SS \t status \t verify \t ...`.
///
/// Malformed lines are skipped rather than failing the batch — one bad record must
/// not cost us the rest of a replayed day.
pub fn parse_attlog(body: &str) -> Vec<AttLogRecord> {
    body.lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() {
                return None;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return None;
            }
            let pin = parts[0].trim();
            let timestamp = parts[1].trim();
            if pin.is_empty() || timestamp.is_empty() {
                return None;
            }
            Some(AttLogRecord {
                pin: pin.to_string(),
                timestamp: timestamp.to_string(),
                status: parts.get(2).map(|s| s.trim().to_string()).unwrap_or_default(),
                verify_mode: parts.get(3).map(|s| s.trim().to_string()).unwrap_or_default(),
            })
        })
        .collect()
}

/// Parses the `ID=..&Return=..&CMD=..` body the terminal POSTs to report a result.
pub fn parse_device_cmd_result(body: &str) -> Option<(i64, i64, String)> {
    let mut id = None;
    let mut ret = None;
    let mut cmd = String::new();
    for pair in body.split('&') {
        let mut kv = pair.splitn(2, '=');
        let key = kv.next()?.trim();
        let value = kv.next().unwrap_or("").trim();
        match key {
            "ID" => id = value.parse::<i64>().ok(),
            "Return" => ret = value.parse::<i64>().ok(),
            "CMD" => cmd = value.to_string(),
            _ => {}
        }
    }
    Some((id?, ret?, cmd))
}

/// Extracts the PIN from an OPERLOG/BIODATA upload line, which is how the terminal
/// tells us an enrolment actually captured something.
pub fn parse_pin_field(line: &str) -> Option<String> {
    for part in line.split('\t') {
        let mut kv = part.splitn(2, '=');
        if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
            if k.trim().eq_ignore_ascii_case("PIN") && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn yyyymmdd(dt: DateTime<Utc>) -> String {
    format!("{:04}{:02}{:02}", dt.year(), dt.month(), dt.day())
}

fn zk_datetime(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Tabs and newlines are field and record separators on the wire, so a name
/// containing either would silently corrupt the record.
fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn dt(y: i32, m: u32, d: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, 12, 0, 0).unwrap()
    }

    #[test]
    fn enabled_user_carries_its_expiry_date() {
        let cmd = user_upsert("42", "Abebe Bekele", true, None, Some(dt(2026, 10, 31)), None, None);
        assert!(cmd.starts_with("DATA UPDATE USERINFO "));
        assert!(cmd.contains("PIN=42"));
        assert!(cmd.contains("Name=Abebe Bekele"));
        assert!(cmd.contains("EndTime=20261031"));
        assert!(cmd.contains("Pri=0"), "members must never be pushed as admins");
    }

    #[test]
    fn a_blocked_member_gets_a_window_that_already_closed() {
        // Access is expressed only as a validity window, which the terminal
        // enforces on its own clock even with this computer switched off.
        let cmd = user_upsert("42", "Abebe", false, None, Some(dt(2026, 10, 31)), None, None);
        assert!(cmd.contains("EndTime=20000102"));
        assert!(!cmd.contains("EndTime=20261031"), "a blocked member keeps no future window");
    }

    #[test]
    fn names_cannot_break_the_record_format() {
        let cmd = user_upsert("7", "Bad\tName\nHere", true, None, None, None, None);
        assert!(!cmd.contains("Bad\tName"));
        assert!(cmd.contains("Name=Bad Name Here"));
    }


    #[test]
    fn the_roster_a_check_returns_is_parsed() {
        // Verbatim from a BioFace D1 answering CHECK on /iclock/querydata. Note uid and
        // pin diverge - uid 2 is PIN 965 - so anything keyed on uid would link the
        // wrong person to the wrong record.
        let body = "user uid=1	cardno=	pin=1	password=	group=1	starttime=20000101	endtime=20000102	name=Mikias Girma	privilege=0	disable=0	verify=0
user uid=2	cardno=	pin=965	password=	group=1	starttime=20000101	endtime=20000102	name=Abdursek Ahimed	privilege=0	disable=0	verify=0
user uid=905	cardno=	pin=905	password=	group=1	starttime=20200101	endtime=20261219	name=Torun Rashi	privilege=0	disable=0	verify=0";
        let rows = parse_table_user(body);
        assert_eq!(rows.len(), 3);

        let get = |row: &Vec<(String, String)>, key: &str| {
            row.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };

        assert_eq!(get(&rows[1], "uid"), "2");
        assert_eq!(get(&rows[1], "pin"), "965", "the PIN is the identity, not the uid");
        assert_eq!(get(&rows[1], "name"), "Abdursek Ahimed");
        assert_eq!(get(&rows[2], "endtime"), "20261219");
        // A name with a space must survive: fields are tab-separated, not space-separated.
        assert_eq!(get(&rows[2], "name"), "Torun Rashi");
    }
    #[test]
    fn access_window_matches_what_the_user_command_sends() {
        // The member screen shows this pair as the window on the terminal, so it must
        // be the pair the command carries - otherwise the screen quietly lies.
        let to = dt(2026, 12, 19);
        let (start, end) = access_window(true, None, Some(to));
        let cmd = ac_user_upsert("978", "yonathan", true, None, Some(to), None, None);
        assert!(cmd.contains(&format!("StartTime={}", start)), "got: {}", cmd);
        assert!(cmd.contains(&format!("EndTime={}", end)), "got: {}", cmd);
        assert_eq!((start.as_str(), end.as_str()), ("20200101", "20261219"));
    }

    #[test]
    fn access_window_is_open_ended_for_staff_and_shut_when_blocked() {
        assert_eq!(
            access_window(true, None, None),
            ("0".to_string(), "0".to_string()),
            "open-ended access must send both ends unlimited, never a mixed window"
        );
        // Blocked people get a window that closed years ago rather than deletion, so
        // their enrolled credentials survive being reinstated.
        assert_eq!(
            access_window(false, None, Some(dt(2030, 1, 1))),
            ("20000101".to_string(), "20000102".to_string())
        );
    }

    #[test]
    fn access_control_firmware_gets_the_user_table_not_userinfo() {
        // A BioFace D1 on push 3.1.2 rejects every DATA command naming USERINFO
        // with -629, while accepting SET OPTION and ENROLL_BIO - the table name is
        // the whole difference.
        let cmd = ac_user_upsert("969", "ayele", true, None, Some(dt(2026, 12, 19)), None, None);
        assert!(cmd.starts_with("DATA UPDATE user "), "got: {}", cmd);
        assert!(!cmd.contains("USERINFO"));
        assert!(cmd.contains("Pin=969"), "the key field is Pin, not PIN");
        assert!(!cmd.contains("PIN="));
        assert!(cmd.contains("EndTime=20261219"));
    }

    #[test]
    fn a_real_expiry_never_ships_with_an_unlimited_start() {
        // Mixing StartTime=0 with a real EndTime produced a window the device could
        // not read, and it refused the scan with "invalid period" even though the
        // member was well inside their subscription.
        let cmd = ac_user_upsert("971", "kebede", true, None, Some(dt(2026, 10, 20)), None, None);
        assert!(!cmd.contains("StartTime=0	"), "got: {}", cmd);
        assert!(cmd.contains("StartTime=20200101"), "got: {}", cmd);
        assert!(cmd.contains("EndTime=20261020"));
    }

    #[test]
    fn both_ends_are_unlimited_together_or_not_at_all() {
        let open = ac_user_upsert("1", "Staff", true, None, None, None, None);
        assert!(open.contains("StartTime=0"));
        assert!(open.contains("EndTime=0"));

        let dated = ac_user_upsert("2", "Member", true, Some(dt(2026, 1, 1)), Some(dt(2026, 12, 31)), None, None);
        assert!(dated.contains("StartTime=20260101"));
        assert!(dated.contains("EndTime=20261231"));
    }

    #[test]
    fn a_captured_template_is_handed_back_so_the_device_keeps_it() {
        // ENROLL_BIO uploads but does not retain; without this write-back the user
        // shows zero faces on the terminal.
        let upload = parse_biodata("TYPE=9	PIN=972	NO=0	MAJOR_VER=40	MINOR_VER=1	TMP=abc123")
            .expect("parse");
        assert_eq!(upload.template, "abc123");
        let cmd = biodata_upsert(&upload);
        assert!(cmd.starts_with("DATA UPDATE biodata "), "got: {}", cmd);
        assert!(cmd.contains("Pin=972"));
        assert!(cmd.contains("Type=9"));
        assert!(cmd.contains("MajorVer=40"));
        assert!(cmd.contains("Tmp=abc123"));
        assert!(cmd.contains("Valid=1"));
    }

    #[test]
    fn version_fields_are_echoed_only_when_the_device_supplied_them() {
        // Face uploads carry MAJOR_VER; fingerprint uploads on this firmware carry
        // none. Sending MajorVer=0 for those got the write-back rejected with -30.
        let finger = parse_biodata("TYPE=1	NO=0	PIN=975	TMP=abc").expect("parse");
        let cmd = biodata_upsert(&finger);
        assert!(!cmd.contains("MajorVer"), "got: {}", cmd);
        assert!(!cmd.contains("MinorVer"), "got: {}", cmd);
        assert!(cmd.contains("Tmp=abc"));

        let face = parse_biodata("TYPE=9	PIN=975	NO=0	MAJOR_VER=40	MINOR_VER=1	TMP=xyz")
            .expect("parse");
        let cmd = biodata_upsert(&face);
        assert!(cmd.contains("MajorVer=40"), "got: {}", cmd);
        assert!(cmd.contains("MinorVer=1"), "got: {}", cmd);
    }

    #[test]
    fn a_granted_scan_becomes_attendance_and_a_refused_one_does_not() {
        // This firmware reports scans as rtlog rather than ATTLOG. Recording a
        // refused scan would credit a member for a day they never got in.
        let body = "time=2026-09-20 17:41:00	pin=977	cardno=0	event=3	verifytype=15";
        let events = parse_rtlog(body);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].pin, "977");
        assert!(events[0].is_granted());

        let denied = parse_rtlog("time=2026-09-20 17:40:07	pin=977	event=23	verifytype=15");
        assert!(!denied[0].is_granted(), "event 23 is a refusal, not a visit");
    }

    #[test]
    fn door_housekeeping_events_are_not_mistaken_for_people() {
        // Sensor and tamper events carry pin=0 and must never reach attendance.
        let body = "time=2026-09-20 17:45:46	pin=0	cardno=0	event=202	verifytype=200";
        assert!(parse_rtlog(body).is_empty());
    }

    #[test]
    fn the_devices_own_user_row_is_readable() {
        // How the validity window is verified without walking to the terminal.
        let body = "user uid=17	cardno=	pin=977	password=	group=1	starttime=20200101	endtime=20270920	name=aman	privilege=0	disable=0";
        let rows = parse_table_user(body);
        assert_eq!(rows.len(), 1);
        let get = |k: &str| rows[0].iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(get("pin").as_deref(), Some("977"));
        assert_eq!(get("endtime").as_deref(), Some("20270920"));
        assert_eq!(get("disable").as_deref(), Some("0"));
    }

    #[test]
    fn the_template_version_is_taken_from_what_the_device_announced() {
        let registry = "DeviceType=acc,~DeviceName=BioFace D1,MThreshold=35,~ZKFPVersion=13,IPAddress=192.168.1.201";
        assert_eq!(parse_zkfp_version(registry).as_deref(), Some("13"));
        assert_eq!(parse_zkfp_version("DeviceType=acc,~ZKFPVersion=0"), None);
        assert_eq!(parse_zkfp_version("DeviceType=acc"), None);
    }

    #[test]
    fn a_user_is_granted_a_door_and_a_time_rule() {
        // Without this the person is recognised at the reader and then refused with
        // "invalid time period" - the user record alone admits nobody.
        let cmd = ac_user_authorize("975", 1, 1);
        assert!(cmd.starts_with("DATA UPDATE userauthorize "), "got: {}", cmd);
        assert!(cmd.contains("Pin=975"));
        assert!(cmd.contains("AuthorizeTimezoneId=1"));
        assert!(cmd.contains("AuthorizeDoorId=1"));
    }

    #[test]
    fn a_time_rule_packs_each_range_as_hhmm_pairs() {
        // 08:00-12:00 is 800 << 16 | 1200.
        assert_eq!(tz_range_value(8 * 60, 12 * 60), (800 << 16) | 1200);
        assert_eq!(tz_range_value(0, 23 * 60 + 59), 2359);
        assert_eq!(tz_range_value(15 * 60 + 30, 17 * 60 + 5), (1530 << 16) | 1705);

        let mut week: [Vec<(u16, u16)>; 7] = Default::default();
        // Monday 15:00-17:00 and 19:00-21:00.
        week[1] = vec![(15 * 60, 17 * 60), (19 * 60, 21 * 60)];
        let cmd = ac_timezone_upsert(2, &week);
        assert!(cmd.starts_with("DATA UPDATE timezone TimezoneId=2\t"), "got: {}", cmd);
        assert!(cmd.contains(&format!("MonTime1={}", (1500 << 16) | 1700)));
        assert!(cmd.contains(&format!("MonTime2={}", (1900 << 16) | 2100)));
        assert!(cmd.contains("MonTime3=0"));
        assert!(cmd.contains("SunTime1=0") && cmd.contains("SatTime3=0"));
        assert!(cmd.contains("Hol3Time3=0"));
        // 1 + 7 days x 3 + 3 holidays x 3 fields.
        assert_eq!(cmd.trim_start_matches("DATA UPDATE timezone ").split('\t').count(), 31);
    }

    #[test]
    fn a_fingerprint_template_keeps_its_slot_on_the_way_back() {
        let upload = parse_biodata("TYPE=1	PIN=972	NO=2	TMP=xyz").expect("parse");
        let cmd = biodata_upsert(&upload);
        assert!(cmd.contains("No=2"), "finger 3 must go back to slot 3: {}", cmd);
        assert!(cmd.contains("Type=1"));
    }

    #[test]
    fn access_control_delete_and_query_use_the_same_table() {
        assert_eq!(ac_user_delete("969"), "DATA DELETE user Pin=969");
        assert_eq!(ac_query_users(), "DATA QUERY user");
    }

    #[test]
    fn an_unlimited_access_window_is_expressed_as_zero() {
        let cmd = ac_user_upsert("1", "Staff", true, None, None, None, None);
        assert!(cmd.contains("StartTime=0"), "got: {}", cmd);
        assert!(cmd.contains("EndTime=0"), "got: {}", cmd);
    }

    #[test]
    fn a_captured_biometric_upload_is_understood() {
        // Exactly the shape the terminal posts to /iclock/cdata?type=BioData once
        // someone has presented themselves.
        let body = "TYPE=9	PIN=969	NO=0	MAJOR_VER=40	MINOR_VER=1	TMP=apUBFjYCAAA";
        let parsed = parse_biodata(body).expect("should parse");
        assert_eq!(parsed.pin, "969");
        assert_eq!(parsed.bio_type, BIO_TYPE_VISIBLE_FACE);
        assert_eq!(parsed.index, 0);
    }

    #[test]
    fn a_fingerprint_upload_keeps_its_slot() {
        let body = "TYPE=1	PIN=42	NO=2	TMP=abc";
        let parsed = parse_biodata(body).expect("should parse");
        assert_eq!(parsed.bio_type, BIO_TYPE_FINGERPRINT);
        assert_eq!(parsed.index, 2, "finger 3 must not be recorded as finger 1");
    }

    #[test]
    fn a_biometric_upload_without_a_pin_is_rejected() {
        assert!(parse_biodata("TYPE=9	NO=0	TMP=abc").is_none());
    }

    #[test]
    fn the_user_record_carries_the_full_documented_field_set() {
        // A BioFace D1 rejected the record with -629 when optional fields were
        // omitted. Every documented field must be present, even when empty.
        let cmd = user_upsert("1142", "leul derebe", true, None, None, None, None);
        for field in ["PIN=", "Name=", "Pri=", "Passwd=", "Card=", "Grp=", "TZ=", "Verify="] {
            assert!(cmd.contains(field), "missing {} in: {}", field, cmd);
        }
    }

    #[test]
    fn the_user_record_uses_no_nonstandard_enable_field() {
        // Access is expressed as a validity window; 'Enable' is not part of the
        // documented record and firmware rejected the whole thing because of it.
        let on = user_upsert("1", "A", true, None, None, None, None);
        let off = user_upsert("1", "A", false, None, None, None, None);
        assert!(!on.contains("Enable="), "got: {}", on);
        assert!(!off.contains("Enable="), "got: {}", off);
    }

    #[test]
    fn a_blocked_member_gets_an_in_range_past_window_not_an_epoch_date() {
        let cmd = user_upsert("1", "A", false, None, None, None, None);
        assert!(cmd.contains("EndTime=20000102"), "got: {}", cmd);
        assert!(!cmd.contains("1970"), "epoch dates are rejected by some firmware");
    }

    #[test]
    fn the_app_is_the_source_of_truth_for_card_and_pin() {
        // The device requires the full field set, so Card and Passwd are always
        // sent — empty when this app holds no such credential.
        //
        // The trade-off is deliberate: a card added directly at the terminal, which
        // the app never recorded, is cleared on the next roster push. Reconciliation
        // reports those as drift rather than letting them diverge silently, and the
        // alternative - omitting the fields - is what the firmware rejected outright.
        let cmd = user_upsert("42", "Abebe", true, None, None, None, None);
        assert!(cmd.contains("Card="));
        assert!(cmd.contains("Passwd="));
        assert!(!cmd.contains("Card=0"), "no value should be invented");
    }

    #[test]
    fn card_and_pin_are_carried_when_present() {
        let cmd = user_upsert("42", "Abebe", true, None, None, Some("00123456"), Some("4321"));
        assert!(cmd.contains("Card=00123456"));
        assert!(cmd.contains("Passwd=4321"));
    }

    #[test]
    fn whitespace_credentials_are_sent_as_empty_not_as_whitespace() {
        let cmd = user_upsert("42", "Abebe", true, None, None, Some("  "), Some(""));
        assert!(cmd.contains("Card=	Grp"), "expected an empty Card field, got: {}", cmd);
        assert!(cmd.contains("Passwd=	Card"), "expected an empty Passwd field, got: {}", cmd);
    }

    #[test]
    fn several_fingers_can_be_enrolled_for_one_user() {
        let first = enroll_bio_indexed("42", BIO_TYPE_FINGERPRINT, 0, 3, true);
        let second = enroll_bio_indexed("42", BIO_TYPE_FINGERPRINT, 1, 3, true);
        assert!(first.contains("NO=0"));
        assert!(second.contains("NO=1"));
        assert_ne!(first, second);
    }

    #[test]
    fn finger_index_stays_within_the_devices_range() {
        assert!(enroll_bio_indexed("42", BIO_TYPE_FINGERPRINT, 99, 3, true).contains("NO=9"));
    }

    #[test]
    fn access_methods_split_into_captured_and_pushed() {
        assert!(AccessMethod::Face.is_captured_at_terminal());
        assert!(AccessMethod::Finger.is_captured_at_terminal());
        // Card and PIN are values on the user record, so they can be granted
        // without the member ever visiting the terminal.
        assert!(!AccessMethod::Card.is_captured_at_terminal());
        assert!(!AccessMethod::Password.is_captured_at_terminal());
    }

    #[test]
    fn access_method_names_round_trip_and_accept_aliases() {
        for m in [
            AccessMethod::Face,
            AccessMethod::Finger,
            AccessMethod::Card,
            AccessMethod::Password,
        ] {
            assert_eq!(AccessMethod::parse(m.as_str()), Some(m));
        }
        assert_eq!(AccessMethod::parse("fingerprint"), Some(AccessMethod::Finger));
        assert_eq!(AccessMethod::parse("PIN"), Some(AccessMethod::Password));
        assert_eq!(AccessMethod::parse("retina"), None);
    }

    #[test]
    fn userinfo_readback_is_parsed_into_fields() {
        let fields = parse_userinfo_line("USER PIN=42\tName=Abebe\tCard=00123456\tPri=0").unwrap();
        let get = |k: &str| {
            fields
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(get("PIN").as_deref(), Some("42"));
        assert_eq!(get("Name").as_deref(), Some("Abebe"));
        assert_eq!(get("Card").as_deref(), Some("00123456"));
        assert!(parse_userinfo_line("   ").is_none());
    }

    #[test]
    fn door_unlock_encodes_door_and_duration_as_hex_pairs() {
        assert_eq!(door_unlock(1, 5), "CONTROL DEVICE 01010105");
        assert_eq!(door_unlock(1, 10), "CONTROL DEVICE 0101010a");
    }

    #[test]
    fn door_unlock_duration_is_clamped_to_a_single_byte() {
        assert_eq!(door_unlock(1, 0), "CONTROL DEVICE 01010101");
        assert_eq!(door_unlock(1, 255), "CONTROL DEVICE 010101fe");
    }

    #[test]
    fn enroll_face_command_matches_the_documented_shape() {
        let cmd = enroll_bio("42", BIO_TYPE_VISIBLE_FACE, 3, true);
        assert!(cmd.starts_with("ENROLL_BIO "));
        assert!(cmd.contains("TYPE=9"));
        assert!(cmd.contains("PIN=42"));
        assert!(cmd.contains("RETRY=3"));
        assert!(cmd.contains("OVERWRITE=1"));
    }

    #[test]
    fn attlog_parses_records_and_tolerates_junk_lines() {
        let body = "42\t2026-09-19 07:31:02\t0\t15\t0\n\
                    \n\
                    garbage\n\
                    9000001\t2026-09-19 07:35:44\t0\t1\t0\r\n";
        let records = parse_attlog(body);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].pin, "42");
        assert_eq!(records[0].timestamp, "2026-09-19 07:31:02");
        assert_eq!(records[1].pin, "9000001");
        assert_eq!(records[1].verify_mode, "1");
    }

    #[test]
    fn log_key_is_stable_across_replays_and_unique_per_scan() {
        let a = AttLogRecord {
            pin: "42".into(),
            timestamp: "2026-09-19 07:31:02".into(),
            status: "0".into(),
            verify_mode: "15".into(),
        };
        let mut b = a.clone();
        b.timestamp = "2026-09-19 07:31:03".into();

        assert_eq!(a.log_key("SN123"), a.log_key("SN123"), "replay must collide");
        assert_ne!(a.log_key("SN123"), b.log_key("SN123"));
        assert_ne!(a.log_key("SN123"), a.log_key("SN999"));
    }

    #[test]
    fn device_cmd_result_is_parsed() {
        let parsed = parse_device_cmd_result("ID=17&Return=0&CMD=DATA UPDATE USERINFO").unwrap();
        assert_eq!(parsed.0, 17);
        assert_eq!(parsed.1, 0);
        assert_eq!(parsed.2, "DATA UPDATE USERINFO");
    }

    #[test]
    fn pin_is_extracted_from_an_operlog_line() {
        assert_eq!(
            parse_pin_field("PIN=42\tFID=9\tValid=1").as_deref(),
            Some("42")
        );
        assert_eq!(parse_pin_field("FID=9\tValid=1"), None);
    }

    #[test]
    fn handshake_subscribes_to_the_tables_we_need() {
        let body = handshake_body("SN123", 3, "0", "0");
        assert!(body.contains("GET OPTION FROM: SN123"));
        assert!(body.contains("TimeZone=3"));
        assert!(body.contains("Realtime=1"));
        assert!(body.contains("AttLog"), "without AttLog the device reports nothing");
    }
}
