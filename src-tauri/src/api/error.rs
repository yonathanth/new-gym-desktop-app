use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(tag = "type", content = "message")]
pub enum ApiError {
    Validation(String),
    NotFound,
    Conflict(String),
    Database(String), // Accepts string for detailed error messages
    Network(String),
    Business(String),
    /// The signed-in user may not do this.
    ///
    /// Distinct from Validation so the UI can tell "you got it wrong" apart from
    /// "you are not allowed", and so a refusal is never mistaken for a bug.
    Unauthorized(String),
    Unknown,
}

/// Refuses a call unless an administrator is signed in.
///
/// Hiding a button is a courtesy to the person using the app; it stops nobody who can
/// reach the command itself. These guards are what actually decide.
pub fn require_admin(svc: &crate::service::ServiceContext) -> Result<(), ApiError> {
    if svc.is_admin() {
        Ok(())
    } else {
        Err(ApiError::Unauthorized(
            "This needs a manager account".to_string(),
        ))
    }
}

/// Refuses a call unless someone is signed in, whatever their role.
///
/// For front-desk work every account may do, but nothing reachable before sign-in
/// may (the backend otherwise answers an unauthenticated call as a receptionist).
pub fn require_session(svc: &crate::service::ServiceContext) -> Result<(), ApiError> {
    svc.session()
        .map(|_| ())
        .ok_or_else(|| ApiError::Unauthorized("Sign in first".to_string()))
}

/// Refuses a call unless the root developer account is signed in.
///
/// Guards the recovery console: listing every account, rewriting any account's
/// credentials, and setting the license. The UI only shows that console to root, but
/// the commands themselves are reachable before sign-in, so the check lives here.
pub fn require_root(svc: &crate::service::ServiceContext) -> Result<(), ApiError> {
    if svc.role() == "root" {
        Ok(())
    } else {
        Err(ApiError::Unauthorized(
            "This needs the developer account".to_string(),
        ))
    }
}

/// Refuses a call unless the signed-in person holds `key` (role default or an admin's
/// grant; see `service::permissions`).
pub fn require_perm(svc: &crate::service::ServiceContext, key: &str) -> Result<(), ApiError> {
    if svc.has_perm(key) {
        Ok(())
    } else {
        let what = crate::service::permissions::find(key)
            .map(|d| d.label)
            .unwrap_or(key);
        Err(ApiError::Unauthorized(format!(
            "Not allowed: your account doesn't have the \"{}\" permission. Ask an admin if you need it.",
            what
        )))
    }
}

impl From<crate::service::service::ServiceError> for ApiError {
    fn from(e: crate::service::service::ServiceError) -> Self {
        match e {
            crate::service::service::ServiceError::Validation(m) => ApiError::Validation(m),
            crate::service::service::ServiceError::NotFound => ApiError::NotFound,
            crate::service::service::ServiceError::Conflict(m) => ApiError::Conflict(m),
            crate::service::service::ServiceError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

impl From<crate::service::additional_service::AdditionalServiceError> for ApiError {
    fn from(e: crate::service::additional_service::AdditionalServiceError) -> Self {
        match e {
            crate::service::additional_service::AdditionalServiceError::Validation(m) => ApiError::Validation(m),
            crate::service::additional_service::AdditionalServiceError::NotFound(m) => ApiError::Business(m),
            crate::service::additional_service::AdditionalServiceError::Database(m) => ApiError::Database(m),
            crate::service::additional_service::AdditionalServiceError::Forbidden(m) => ApiError::Unauthorized(m),
        }
    }
}

impl From<crate::service::service_usage::ServiceUsageError> for ApiError {
    fn from(e: crate::service::service_usage::ServiceUsageError) -> Self {
        match e {
            crate::service::service_usage::ServiceUsageError::Validation(m) => ApiError::Validation(m),
            crate::service::service_usage::ServiceUsageError::NotFound(m) => ApiError::Business(m),
            crate::service::service_usage::ServiceUsageError::Database(m) => ApiError::Database(m.to_string()),
        }
    }
}

impl From<crate::service::discount::DiscountError> for ApiError {
    fn from(e: crate::service::discount::DiscountError) -> Self {
        match e {
            crate::service::discount::DiscountError::Validation(m) => ApiError::Validation(m),
            crate::service::discount::DiscountError::NotFound(m) => ApiError::Business(m),
            crate::service::discount::DiscountError::Conflict(m) => ApiError::Conflict(m),
            crate::service::discount::DiscountError::Database => ApiError::Database("Database error".to_string()),
        }
    }
}

impl From<crate::service::finance_cut::FinanceCutError> for ApiError {
    fn from(e: crate::service::finance_cut::FinanceCutError) -> Self {
        match e {
            crate::service::finance_cut::FinanceCutError::InvalidName => ApiError::Validation("Cut name cannot be empty".to_string()),
            crate::service::finance_cut::FinanceCutError::InvalidValue(m) => ApiError::Validation(m),
            crate::service::finance_cut::FinanceCutError::NotFound(id) => ApiError::Business(format!("Finance cut #{} not found", id)),
            crate::service::finance_cut::FinanceCutError::Database(m) => ApiError::Database(m.to_string()),
        }
    }
}

impl From<crate::service::schedule::ScheduleError> for ApiError {
    fn from(e: crate::service::schedule::ScheduleError) -> Self {
        match e {
            crate::service::schedule::ScheduleError::InvalidName => ApiError::Validation("Schedule name cannot be empty".to_string()),
            crate::service::schedule::ScheduleError::InvalidTitle => ApiError::Validation("Class title cannot be empty".to_string()),
            crate::service::schedule::ScheduleError::InvalidDayOfWeek(d) => ApiError::Validation(format!("Invalid day of week: {} (must be 1 for Mon through 7 for Sun)", d)),
            crate::service::schedule::ScheduleError::InvalidTimeRange => ApiError::Validation("Start time must be before end time".to_string()),
            crate::service::schedule::ScheduleError::NotFound(id) => ApiError::Business(format!("Schedule #{} not found", id)),
            crate::service::schedule::ScheduleError::ItemNotFound(id) => ApiError::Business(format!("Schedule item #{} not found", id)),
            crate::service::schedule::ScheduleError::Database(m) => ApiError::Database(m.to_string()),
        }
    }
}


