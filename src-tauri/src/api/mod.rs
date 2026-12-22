#[tauri::command]
pub async fn health_check() -> Result<String, String> { Ok("ok".into()) }

#[tauri::command]
pub async fn db_ready() -> Result<bool, String> { Ok(true) }

#[tauri::command]
pub async fn fingerprint_status_get() -> Result<serde_json::Value, String> {
	let cell = crate::service::LAST_FP_STATUS.get_or_init(|| std::sync::Arc::new(std::sync::Mutex::new(None)));
	match cell.lock() {
		Ok(guard) => Ok(guard.clone().unwrap_or_else(|| serde_json::json!({ "type": "unknown" }))),
		Err(_) => Err("lock_error".into()),
	}
}

pub mod service;
pub mod access_schedule;
pub mod member;
pub mod status;
pub mod subscription_change;
pub mod audit;
pub mod error;
pub mod notification;
pub mod analytics;
pub mod settings;
pub mod import_export;
pub mod license;
pub mod pin;
pub mod attendance;
pub mod potential_customer;
pub mod fingerprint;
pub mod logs;
pub mod financial;
pub mod finance_reset;
pub mod inventory;
pub mod clock;
pub mod reports;
pub mod sync;
pub mod health_metrics;
pub mod staff;
pub mod sms;
pub mod user;
pub mod additional_service;
pub mod service_usage;
pub mod discount;
pub mod finance_cut;
pub mod schedule;
pub mod device;
pub mod device_access;
pub mod people;
pub mod freeze;
pub mod member_group;
pub mod payroll;
pub mod online_payment;

