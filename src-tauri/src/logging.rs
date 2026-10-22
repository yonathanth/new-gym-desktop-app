use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, Registry, fmt, EnvFilter, Layer};
use tracing_appender::{rolling, non_blocking};
use serde::{Serialize, Deserialize};
use chrono::{DateTime, Utc};
use uuid::Uuid;
use tauri::Manager;
use tokio::io::AsyncSeekExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorContext {
    pub error_id: String,
    pub timestamp: DateTime<Utc>,
    pub component: String,
    pub operation: String,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub request_id: Option<String>,
    pub user_action: Option<String>,
    pub additional_data: serde_json::Value,
}

impl ErrorContext {
    pub fn new(component: &str, operation: &str) -> Self {
        Self {
            error_id: Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            component: component.to_string(),
            operation: operation.to_string(),
            member_id: None,
            service_id: None,
            request_id: None,
            user_action: None,
            additional_data: serde_json::Value::Null,
        }
    }

    pub fn with_member_id(mut self, member_id: i64) -> Self {
        self.member_id = Some(member_id);
        self
    }

    pub fn with_service_id(mut self, service_id: i64) -> Self {
        self.service_id = Some(service_id);
        self
    }

    pub fn with_request_id(mut self, request_id: String) -> Self {
        self.request_id = Some(request_id);
        self
    }

    pub fn with_user_action(mut self, action: &str) -> Self {
        self.user_action = Some(action.to_string());
        self
    }

    pub fn with_data(mut self, data: serde_json::Value) -> Self {
        self.additional_data = data;
        self
    }
}

pub struct AppLogger {
    log_dir: PathBuf,
}

impl AppLogger {
    pub fn new(app: &tauri::App) -> Result<Self, Box<dyn std::error::Error>> {
        // Create logs directory in app data directory
        let app_data_dir = app.path().app_data_dir()
            .map_err(|e| format!("Failed to get app data dir: {}", e))?;
        
        let log_dir = app_data_dir.join("logs");
        std::fs::create_dir_all(&log_dir)
            .map_err(|e| format!("Failed to create logs directory: {}", e))?;

        Ok(Self { log_dir })
    }

    pub fn init(&self) -> Result<(), Box<dyn std::error::Error>> {
        // Create rolling file appender with daily rotation for comprehensive logging
        // This prevents huge files while keeping all debug information
        let file_appender = rolling::daily(&self.log_dir, "gym-app.log");
        let (file_writer, _guard) = non_blocking(file_appender);

        // Create separate error log file with same strategy
        let error_file_appender = rolling::daily(&self.log_dir, "gym-app-errors.log");
        let (error_file_writer, _error_guard) = non_blocking(error_file_appender);

        // Set focused logging for production - info, warn, error only
        // This reduces log size significantly while keeping essential information
        let default_level = "info"; // Only capture info, warn, and error levels
        let env_filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new(default_level));

        // Console output for development only - minimal to reduce performance impact
        let console_layer = fmt::layer()
            .with_target(false) // Reduce console noise
            .with_thread_ids(false)
            .with_line_number(false)
            .with_filter(EnvFilter::new("warn")); // Only show warnings and errors on console

        // File output for all logs with performance optimizations
        let file_layer = fmt::layer()
            .with_writer(file_writer)
            .with_target(true)
            .with_thread_ids(false) // Reduce file size
            .with_line_number(false) // Reduce file size
            .with_ansi(false)
            .json()
            .with_filter(env_filter.clone());

        // Error-only file output
        let error_file_layer = fmt::layer()
            .with_writer(error_file_writer)
            .with_target(true)
            .with_thread_ids(false)
            .with_line_number(false)
            .with_ansi(false)
            .json()
            .with_filter(EnvFilter::new("error"));

        // Initialize tracing subscriber
        Registry::default()
            .with(console_layer)
            .with(file_layer)
            .with(error_file_layer)
            .init();

        tracing::info!(
            component = "logging",
            operation = "init",
            log_dir = %self.log_dir.display(),
            log_level = %default_level,
            performance_mode = "focused_logging",
            console_filter = "warn_only",
            file_rotation = "daily",
            "Logging system initialized - capturing info, warn, and error logs only for reduced disk usage"
        );

        // Store guards globally to prevent them from being dropped
        std::mem::forget(_guard);
        std::mem::forget(_error_guard);

        Ok(())
    }

    pub fn get_log_dir(&self) -> &PathBuf {
        &self.log_dir
    }
}

// Structured logging macros for different error categories

#[macro_export]
macro_rules! log_database_error {
    ($ctx:expr, $error:expr, $($arg:tt)*) => {
        tracing::error!(
            component = $ctx.component,
            operation = $ctx.operation,
            error_id = $ctx.error_id,
            member_id = $ctx.member_id,
            service_id = $ctx.service_id,
            request_id = $ctx.request_id,
            user_action = $ctx.user_action,
            error_type = "database",
            error = %$error,
            additional_data = %$ctx.additional_data,
            $($arg)*
        );
    };
}

#[macro_export]
macro_rules! log_fingerprint_error {
    ($ctx:expr, $error:expr, $($arg:tt)*) => {
        tracing::error!(
            component = $ctx.component,
            operation = $ctx.operation,
            error_id = $ctx.error_id,
            member_id = $ctx.member_id,
            service_id = $ctx.service_id,
            request_id = $ctx.request_id,
            user_action = $ctx.user_action,
            error_type = "fingerprint",
            error = %$error,
            additional_data = %$ctx.additional_data,
            $($arg)*
        );
    };
}

#[macro_export]
macro_rules! log_business_error {
    ($ctx:expr, $error:expr, $($arg:tt)*) => {
        tracing::error!(
            component = $ctx.component,
            operation = $ctx.operation,
            error_id = $ctx.error_id,
            member_id = $ctx.member_id,
            service_id = $ctx.service_id,
            request_id = $ctx.request_id,
            user_action = $ctx.user_action,
            error_type = "business_logic",
            error = %$error,
            additional_data = %$ctx.additional_data,
            $($arg)*
        );
    };
}

#[macro_export]
macro_rules! log_api_error {
    ($ctx:expr, $error:expr, $($arg:tt)*) => {
        tracing::error!(
            component = $ctx.component,
            operation = $ctx.operation,
            error_id = $ctx.error_id,
            member_id = $ctx.member_id,
            service_id = $ctx.service_id,
            request_id = $ctx.request_id,
            user_action = $ctx.user_action,
            error_type = "api",
            error = %$error,
            additional_data = %$ctx.additional_data,
            $($arg)*
        );
    };
}

#[macro_export]
macro_rules! log_operation_info {
    ($ctx:expr, $($arg:tt)*) => {
        tracing::info!(
            component = $ctx.component,
            operation = $ctx.operation,
            member_id = $ctx.member_id,
            service_id = $ctx.service_id,
            request_id = $ctx.request_id,
            user_action = $ctx.user_action,
            additional_data = %$ctx.additional_data,
            $($arg)*
        );
    };
}

#[macro_export]
macro_rules! log_operation_warn {
    ($ctx:expr, $message:expr, $($arg:tt)*) => {
        tracing::warn!(
            component = $ctx.component,
            operation = $ctx.operation,
            member_id = $ctx.member_id,
            service_id = $ctx.service_id,
            request_id = $ctx.request_id,
            user_action = $ctx.user_action,
            additional_data = %$ctx.additional_data,
            message = $message,
            $($arg)*
        );
    };
}

// Log reader for viewing logs from the app
#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub component: String,
    pub operation: String,
    pub message: String,
    pub error_id: Option<String>,
    pub member_id: Option<i64>,
    pub service_id: Option<i64>,
    pub error_type: Option<String>,
    pub additional_data: Option<serde_json::Value>,
}

pub struct LogReader {
    log_dir: PathBuf,
}

impl LogReader {
    pub fn new(log_dir: PathBuf) -> Self {
        Self { log_dir }
    }

    pub async fn get_recent_logs(&self, limit: usize) -> Result<Vec<LogEntry>, Box<dyn std::error::Error>> {
        // Look for the most recent log file (with date suffix)
        let log_files = self.find_log_files("gym-app.log")?;
        let log_file = log_files.into_iter().next()
            .ok_or("No log files found")?;
        
        if !log_file.exists() {
            return Ok(Vec::new());
        }

        // Performance optimization: Read only the last N lines instead of entire file
        let content = self.read_last_lines(&log_file, limit * 2).await?; // Read 2x limit for safety
        let lines: Vec<&str> = content.lines().collect();
        
        let mut entries = Vec::new();
        
        // Parse recent log lines (JSON format)
        for line in lines.iter().rev().take(limit) {
            if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(line) {
                let entry = LogEntry {
                    timestamp: json_value.get("timestamp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    level: json_value.get("level")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    component: json_value.get("fields")
                        .and_then(|f| f.get("component"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    operation: json_value.get("fields")
                        .and_then(|f| f.get("operation"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    message: json_value.get("fields")
                        .and_then(|f| f.get("message"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(
                            json_value.get("message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("no message")
                        )
                        .to_string(),
                    error_id: json_value.get("fields")
                        .and_then(|f| f.get("error_id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    member_id: json_value.get("fields")
                        .and_then(|f| f.get("member_id"))
                        .and_then(|v| v.as_i64()),
                    service_id: json_value.get("fields")
                        .and_then(|f| f.get("service_id"))
                        .and_then(|v| v.as_i64()),
                    error_type: json_value.get("fields")
                        .and_then(|f| f.get("error_type"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    additional_data: json_value.get("fields")
                        .and_then(|f| f.get("additional_data"))
                        .cloned(),
                };
                entries.push(entry);
            }
        }
        
        entries.reverse(); // Return in chronological order
        Ok(entries)
    }

    pub async fn get_error_logs(&self, limit: usize) -> Result<Vec<LogEntry>, Box<dyn std::error::Error>> {
        // Look for the most recent error log file (with date suffix)
        let error_log_files = self.find_log_files("gym-app-errors.log")?;
        let error_log_file = error_log_files.into_iter().next()
            .ok_or("No error log files found")?;
        
        if !error_log_file.exists() {
            return Ok(Vec::new());
        }

        // Performance optimization: Read only the last N lines instead of entire file
        let content = self.read_last_lines(&error_log_file, limit * 2).await?;
        let lines: Vec<&str> = content.lines().collect();
        
        let mut entries = Vec::new();
        
        for line in lines.iter().rev().take(limit) {
            if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(line) {
                let entry = LogEntry {
                    timestamp: json_value.get("timestamp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    level: json_value.get("level")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ERROR")
                        .to_string(),
                    component: json_value.get("fields")
                        .and_then(|f| f.get("component"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    operation: json_value.get("fields")
                        .and_then(|f| f.get("operation"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    message: json_value.get("fields")
                        .and_then(|f| f.get("message"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(
                            json_value.get("message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("no message")
                        )
                        .to_string(),
                    error_id: json_value.get("fields")
                        .and_then(|f| f.get("error_id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    member_id: json_value.get("fields")
                        .and_then(|f| f.get("member_id"))
                        .and_then(|v| v.as_i64()),
                    service_id: json_value.get("fields")
                        .and_then(|f| f.get("service_id"))
                        .and_then(|v| v.as_i64()),
                    error_type: json_value.get("fields")
                        .and_then(|f| f.get("error_type"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    additional_data: json_value.get("fields")
                        .and_then(|f| f.get("additional_data"))
                        .cloned(),
                };
                entries.push(entry);
            }
        }
        
        entries.reverse();
        Ok(entries)
    }

    pub async fn search_logs_by_error_id(&self, error_id: &str) -> Result<Vec<LogEntry>, Box<dyn std::error::Error>> {
        // Look for the most recent log file (with date suffix)
        let log_files = self.find_log_files("gym-app.log")?;
        let log_file = log_files.into_iter().next()
            .ok_or("No log files found")?;
        
        if !log_file.exists() {
            return Ok(Vec::new());
        }

        let content = tokio::fs::read_to_string(&log_file).await?;
        let mut entries = Vec::new();
        
        for line in content.lines() {
            if line.contains(error_id) {
                if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(line) {
                    let entry = LogEntry {
                        timestamp: json_value.get("timestamp")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string(),
                        level: json_value.get("level")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string(),
                        component: json_value.get("fields")
                            .and_then(|f| f.get("component"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string(),
                        operation: json_value.get("fields")
                            .and_then(|f| f.get("operation"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string(),
                        message: json_value.get("fields")
                            .and_then(|f| f.get("message"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(
                                json_value.get("message")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("no message")
                            )
                            .to_string(),
                        error_id: json_value.get("fields")
                            .and_then(|f| f.get("error_id"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        member_id: json_value.get("fields")
                            .and_then(|f| f.get("member_id"))
                            .and_then(|v| v.as_i64()),
                        service_id: json_value.get("fields")
                            .and_then(|f| f.get("service_id"))
                            .and_then(|v| v.as_i64()),
                        error_type: json_value.get("fields")
                            .and_then(|f| f.get("error_type"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        additional_data: json_value.get("fields")
                            .and_then(|f| f.get("additional_data"))
                            .cloned(),
                    };
                    entries.push(entry);
                }
            }
        }
        
        Ok(entries)
    }

    // Helper function to find log files with date suffixes
    fn find_log_files(&self, base_name: &str) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
        let mut log_files = Vec::new();
        
        // Read directory entries
        let entries = std::fs::read_dir(&self.log_dir)?;
        
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            
            if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                // Check if file matches pattern: base_name.YYYY-MM-DD
                if file_name.starts_with(base_name) && file_name.contains('.') {
                    log_files.push(path);
                }
            }
        }
        
        // Sort by modification time (most recent first)
        log_files.sort_by(|a, b| {
            let a_time = a.metadata().ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            let b_time = b.metadata().ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            b_time.cmp(&a_time) // Reverse order (newest first)
        });
        
        Ok(log_files)
    }

    // Performance optimization: Read only the last N lines of a file
    // This is crucial for comprehensive logging - prevents memory issues with large log files
    async fn read_last_lines(&self, file_path: &PathBuf, max_lines: usize) -> Result<String, Box<dyn std::error::Error>> {
        use std::io::{BufRead, BufReader, SeekFrom};
        
        let mut file = tokio::fs::File::open(file_path).await?;
        
        // For very large files, read from the end to avoid loading entire file into memory
        let file_size = file.metadata().await?.len();
        if file_size > 10 * 1024 * 1024 { // 10MB threshold
            // For large files, seek to near the end and read backwards
            let seek_pos = if file_size > (max_lines * 200) as u64 {
                file_size - (max_lines * 200) as u64
            } else {
                0
            };
            file.seek(SeekFrom::Start(seek_pos)).await?;
        }
        
        let reader = BufReader::new(file.into_std().await);
        let lines: Result<Vec<_>, _> = reader.lines().collect();
        let lines = lines?;
        
        // Take only the last N lines
        let start_idx = if lines.len() > max_lines {
            lines.len() - max_lines
        } else {
            0
        };
        
        Ok(lines[start_idx..].join("\n"))
    }

    // Get log file sizes for performance monitoring
    pub async fn get_log_sizes(&self) -> Result<Vec<(String, u64)>, Box<dyn std::error::Error>> {
        let mut sizes = Vec::new();
        
        // Check main log files
        let log_files = self.find_log_files("gym-app.log")?;
        for log_file in log_files {
            if let Ok(metadata) = log_file.metadata() {
                let size = metadata.len();
                if let Some(file_name) = log_file.file_name().and_then(|n| n.to_str()) {
                    sizes.push((file_name.to_string(), size));
                }
            }
        }
        
        // Check error log files
        let error_log_files = self.find_log_files("gym-app-errors.log")?;
        for error_log_file in error_log_files {
            if let Ok(metadata) = error_log_file.metadata() {
                let size = metadata.len();
                if let Some(file_name) = error_log_file.file_name().and_then(|n| n.to_str()) {
                    sizes.push((file_name.to_string(), size));
                }
            }
        }
        
        Ok(sizes)
    }

    // Clean up old log files to prevent disk space issues
    pub async fn cleanup_old_logs(&self, days_to_keep: u32) -> Result<String, Box<dyn std::error::Error>> {
        let cutoff_date = chrono::Utc::now() - chrono::Duration::days(days_to_keep as i64);
        let mut deleted_count = 0;
        let mut total_size_freed = 0u64;

        // Clean up main log files
        let log_files = self.find_log_files("gym-app.log")?;
        for log_file in log_files {
            if let Ok(metadata) = log_file.metadata() {
                if let Ok(modified) = metadata.modified() {
                    let modified_date = chrono::DateTime::<chrono::Utc>::from(modified);
                    if modified_date < cutoff_date {
                        let size = metadata.len();
                        total_size_freed += size;
                        let _ = std::fs::remove_file(&log_file);
                        deleted_count += 1;
                    }
                }
            }
        }

        // Clean up error log files
        let error_log_files = self.find_log_files("gym-app-errors.log")?;
        for error_log_file in error_log_files {
            if let Ok(metadata) = error_log_file.metadata() {
                if let Ok(modified) = metadata.modified() {
                    let modified_date = chrono::DateTime::<chrono::Utc>::from(modified);
                    if modified_date < cutoff_date {
                        let size = metadata.len();
                        total_size_freed += size;
                        let _ = std::fs::remove_file(&error_log_file);
                        deleted_count += 1;
                    }
                }
            }
        }

        Ok(format!(
            "Cleaned up {} old log files, freed {:.2} MB of disk space",
            deleted_count,
            total_size_freed as f64 / 1024.0 / 1024.0
        ))
    }
}
