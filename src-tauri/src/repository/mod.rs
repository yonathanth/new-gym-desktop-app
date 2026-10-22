use sqlx::SqlitePool;

#[derive(Clone)]
pub struct RepositoryContext {
    pub pool: SqlitePool,
}

pub mod service;
pub mod member;
pub mod member_relation;
pub mod member_group;
pub mod potential_customer;
pub mod status;
pub mod freeze_history;
pub mod plan_history;
pub mod subscription_change;
pub mod plan_change;
pub mod notification;
pub mod analytics;
pub mod settings;
pub mod attendance;
pub mod financial;
pub mod reports;
pub mod health_metrics;
pub mod staff;
pub mod sms;
pub mod additional_service;
pub mod service_usage;
pub mod discount;
pub mod finance_cut;
pub mod schedule;
pub mod device_access;
pub mod device;

