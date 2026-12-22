mod api;
mod db;
mod repository;
mod service;
mod logging;
mod dbdump;
use tauri::Manager;
use crate::logging::{AppLogger, ErrorContext};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_fs::init())
    .on_window_event(|_window, event| {
      match event {
        tauri::WindowEvent::CloseRequested { .. } => {
          // Cleanup sidecar process before closing
          crate::service::FingerprintManagerHandle::cleanup_sidecar();
        }
        _ => {}
      }
    })
    .setup(|app| {
      // Initialize enhanced logging system
      let logger = AppLogger::new(app).expect("Failed to create logger");
      logger.init().expect("Failed to initialize logging");
      
      let handle = app.handle();
      tauri::async_runtime::block_on(async move {
        let pool = crate::db::init_pool(&handle).await.expect("db init failed");
        let repo = crate::repository::RepositoryContext { pool };
        let svc = crate::service::ServiceContext::new(repo);
        
        // Store logger for API access
        handle.manage(logger);
        
        // Ensure system settings row exists on startup
        if let Err(e) = crate::repository::settings::get_or_init(&svc.repo.pool).await {
          let ctx = ErrorContext::new("settings", "init")
            .with_data(serde_json::json!({"error": e.to_string()}));
          crate::log_database_error!(ctx, e, "Failed to ensure system_settings row");
        }

        // The audit log keeps a month; older entries go on every start.
        match crate::api::audit::purge_old(&svc.repo.pool).await {
          Ok(n) if n > 0 => log::info!("Audit log: removed {} entries older than {} days", n, crate::api::audit::RETENTION_DAYS),
          Ok(_) => {}
          Err(e) => log::warn!("Audit log cleanup failed: {}", e),
        }

        // Run automatic status transitions on startup
        let startup_ctx = ErrorContext::new("status_engine", "startup");
        crate::log_operation_info!(startup_ctx, "Running automatic status transitions on startup");
        
        match crate::service::status::run_automatic_status_transitions(&svc.repo, Some(&handle)).await {
          Ok(result) => {
            let success_ctx = ErrorContext::new("status_engine", "startup_complete")
              .with_data(serde_json::json!({
                "transitions_processed": result.transitions_processed,
                "members_updated": result.members_updated,
                "errors": result.errors
              }));
            crate::log_operation_info!(success_ctx, "Status engine completed successfully");
            
            if !result.errors.is_empty() {
              let warning_ctx = ErrorContext::new("status_engine", "startup_warnings")
                .with_data(serde_json::json!({"errors": result.errors}));
              crate::log_operation_warn!(warning_ctx, "Status engine completed with warnings",);
            }
          }
          Err(e) => {
            let error_ctx = ErrorContext::new("status_engine", "startup_failed")
              .with_data(serde_json::json!({"error": e.to_string()}));
            crate::log_business_error!(error_ctx, e, "Failed to run status engine on startup");
          }
        }
        
        // Exactly one access device governs the gym. Which one is the setting in
        // Settings -> Access Device, and it decides what starts here: the USB
        // fingerprint sidecar, or the network terminal's PUSH listener. Running both
        // would put two independent match streams into the same attendance pipeline.
        //
        // A fresh install has the terminal seeded but disabled, so the USB reader
        // remains the default and existing gyms are unaffected by the upgrade.
        {
          let device_handle = handle.clone();
          let device_repo = svc.repo.clone();
          tauri::async_runtime::spawn(async move {
            let terminal = match crate::repository::device::get_primary(&device_repo.pool).await {
              Ok(t) => t,
              Err(e) => {
                log::error!("Failed to read access device config: {}", e);
                None
              }
            };

            let terminal_active = terminal
              .as_ref()
              .map(|t| t.enabled != 0 && t.kind == crate::service::device::KIND_SENSEFACE_7A)
              .unwrap_or(false);

            if terminal_active {
              let terminal = terminal.expect("checked above");
              crate::service::device_log::info(format!("Startup: network terminal '{}' is the active access device", terminal.name));

              // Announce loss of contact rather than only rendering it on a screen
              // nobody has open.
              crate::service::device_watchdog::start(&device_handle, &device_repo);

              if terminal.transport == "push" {
                let port = terminal.push_server_port.clamp(1, 65535) as u16;
                crate::service::device_push::start(&device_handle, &device_repo, port);
              }

              // Clear links to people who no longer exist. Not a push: an orphaned row
              // holds its PIN under a unique index, so leaving it would deny that PIN
              // to whoever is issued the same id next.
              match crate::service::device_sync::purge_orphaned_enrollments(&device_repo).await {
                Ok(0) => {}
                Ok(n) => log::info!("Cleared {} link(s) to deleted people on startup", n),
                Err(e) => log::debug!("Orphan purge on startup skipped: {}", e),
              }

              // Deliberately no roster push here. Records reach the terminal when
              // someone is saved, renewed or expires, and otherwise only when a person
              // asks for it — from Sync Now or the device reconcile page.
            } else if terminal
              .as_ref()
              .map(|t| t.kind == crate::service::device::KIND_DSF881)
              .unwrap_or(false)
            {
              // DS-F881 terminals are reached over their own HTTP API when needed, so
              // there is no listener to start. Above all, the USB fingerprint sidecar
              // must not start: it would feed a second match stream into attendance.
              crate::service::device_log::info("Startup: DS-F881 terminals are the active access device");
              match crate::service::dsf881_sync::purge_orphans(&device_repo).await {
                Ok(0) => {}
                Ok(n) => log::info!("Cleared {} DS-F881 link(s) to deleted people on startup", n),
                Err(e) => log::debug!("DS-F881 orphan purge on startup skipped: {}", e),
              }
              // Sends queued changes to each terminal and collects scans. It idles
              // while the terminals are switched off in Settings.
              crate::service::dsf881_sync::start_worker(&device_handle, &device_repo);
            } else {
              crate::service::device_log::info("Startup: USB fingerprint reader is the active access device. Select the SenseFace terminal in Settings and restart to use it instead.");
              #[cfg(target_os = "windows")]
              {
                crate::service::FingerprintManagerHandle::spawn_and_load_templates(
                  &device_handle,
                  &device_repo,
                )
                .await;
              }
            }
          });
        }

        // No periodic sweep.
        //
        // Re-pushing on a timer meant the app quietly decided what the terminal should
        // hold, and a mismatch was resolved without anyone seeing it happen. Differences
        // between the two rosters are now shown on the device reconcile page and acted on
        // by a person. Changes still reach the door as they are made; nothing re-sends
        // itself behind the operator's back.

        // Clone repo for sync manager, potential customer manager, and SMS scheduler before managing svc
        let sync_repo = svc.repo.clone();
        let pc_sync_repo = svc.repo.clone();
        let sms_repo = svc.repo.clone();
        
        handle.manage(svc);
        
        // Initialize background sync manager
        let sync_manager = crate::service::sync::SyncManager::new(sync_repo);
        sync_manager.start_background_sync();
        
        // Initialize background potential customer fetch manager
        let pc_sync_manager = crate::service::potential_customer::PotentialCustomerSyncManager::new(pc_sync_repo);
        pc_sync_manager.start_background_fetch();
        
        // SMS auto-send: run daily at 9:00 local when app is open and auto_send is enabled
        let outreach_repo = sms_repo.clone();
        tauri::async_runtime::spawn(async move {
            crate::service::sms::run_sms_scheduler_loop(sms_repo).await;
        });
        // Absent and inactive members: from 9:00, once a day / week / month
        let payroll_repo = outreach_repo.clone();
        tauri::async_runtime::spawn(async move {
            crate::service::sms_outreach::run_scheduler_loop(outreach_repo).await;
        });
        // Payroll: payouts kept current, approvals from the website recorded, and
        // personal-training trainers released when their add-on ends.
        let online_pay_repo = payroll_repo.clone();
        tauri::async_runtime::spawn(async move {
            crate::service::payroll::run_scheduler_loop(payroll_repo).await;
        });
        // Online renewals paid on the website: collected into the inbox for staff.
        tauri::async_runtime::spawn(async move {
            crate::service::online_payment::run_scheduler_loop(online_pay_repo).await;
        });
      });

      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      crate::api::health_check, 
      crate::api::db_ready,
        // Service
      crate::api::service::api_service_create,
      crate::api::service::api_service_list,
      crate::api::service::api_service_update,
      crate::api::service::api_service_delete,
      crate::api::service::api_service_category_counts,
      crate::api::service::api_price_history,
      crate::api::service::api_sponsored_list,
      crate::api::service::api_sponsored_set,
        // Member
      crate::api::member::api_member_create,
      crate::api::member::api_member_list,
      crate::api::member::api_member_counts,
      crate::api::member::api_member_plan_history,
      crate::api::member::api_member_get_by_id,
      crate::api::member::api_member_update,
      crate::api::member::api_member_delete,
        // Status
      crate::api::status::api_trigger_status_engine,
      crate::api::status::api_activate_pending_member,
      crate::api::status::api_member_subscription_payment,
      crate::api::member::api_members_on_phone,
      crate::api::member::api_member_relations,
      crate::api::member::api_member_link_relation,
      crate::api::member::api_member_unlink_relation,
        // Groups
      crate::api::member_group::api_member_group_list,
      crate::api::member_group::api_member_group_get,
      crate::api::member_group::api_member_group_for_member,
      crate::api::member_group::api_member_group_index,
      crate::api::member_group::api_member_group_create,
      crate::api::member_group::api_member_group_renew,
      crate::api::member_group::api_member_group_assign_existing,
      crate::api::member_group::api_member_group_update,
      crate::api::member_group::api_member_group_remove_member,
      crate::api::member_group::api_member_group_add_member,
      crate::api::member_group::api_member_group_activate,
      crate::api::member_group::api_member_group_start_members,
      crate::api::device_access::api_device_relink_all,
      crate::api::settings::api_settings_update_group_assign,
      crate::api::settings::api_settings_update_relink,
      crate::api::status::api_freeze_member,
      crate::api::status::api_unfreeze_member,
      crate::api::status::api_deactivate_member,
      crate::api::status::api_reactivate_member,
      crate::api::subscription_change::api_member_renew_ahead,
      crate::api::subscription_change::api_member_queued_plan,
      crate::api::subscription_change::api_member_cancel_renewal,
      crate::api::subscription_change::api_member_corrections,
      crate::api::subscription_change::api_member_addon_periods,
      crate::api::subscription_change::api_plan_change_policy_get,
      crate::api::subscription_change::api_plan_change_policy_set,
      crate::api::subscription_change::api_member_plan_change_quote,
      crate::api::subscription_change::api_member_change_plan,
      crate::api::subscription_change::api_member_plan_changes,
      crate::api::additional_service::api_member_subscription_correct,
        // Notification
      crate::api::notification::api_notification_create,
      crate::api::notification::api_notification_list,
      crate::api::notification::api_notification_delete,
      crate::api::notification::api_notification_mark_read,
      crate::api::notification::api_notification_mark_all_read,
      crate::api::notification::api_notification_unread_count,
        // Analytics
        crate::api::analytics::api_analytics_overall_stats,
        crate::api::analytics::api_analytics_get,
        crate::api::analytics::api_analytics_member_distribution_status,
        crate::api::analytics::api_analytics_member_distribution_service,
        crate::api::analytics::api_analytics_attendance,
        crate::api::analytics::api_analytics_overall_for_period,
        crate::api::analytics::api_analytics_hourly_attendance,
        // Reports
        crate::api::reports::api_reports_financial_tables,
        // Attendance
        crate::api::attendance::api_attendance_check_in_by_member_id,
        crate::api::attendance::api_attendance_list_by_date,
        crate::api::attendance::api_attendance_count_by_date,
        crate::api::attendance::api_attendance_stats_by_date,
        // Potential Customers
        crate::api::potential_customer::api_potential_customer_fetch,
        crate::api::potential_customer::api_potential_customer_list,
        crate::api::potential_customer::api_potential_customer_delete,
        crate::api::potential_customer::api_potential_customer_convert,
        crate::api::potential_customer::api_potential_customer_create,
        crate::api::potential_customer::api_potential_customer_update,
        crate::api::potential_customer::api_potential_customer_set_status,
        crate::api::potential_customer::api_potential_customer_counts,
        // Settings
        crate::api::settings::api_settings_get,
        crate::api::settings::api_settings_update_calendar,
        crate::api::settings::api_settings_update_gym_name,
        crate::api::settings::api_settings_update_attendance_session_timeout,
        crate::api::settings::api_settings_update_trainer_add_on_default,
        crate::api::settings::api_settings_update_registration_fee_default,
        // Import/Export
        crate::api::import_export::api_export_data,
        crate::api::import_export::api_import_data,
        // License
        crate::api::license::api_license_status,
        crate::api::license::api_license_apply,
        crate::api::license::api_license_clear,
        crate::api::license::api_license_root_set,
        crate::api::license::api_recovery_apply,
        // PIN
        crate::api::pin::api_pin_status,
        crate::api::pin::api_pin_enable,
        crate::api::pin::api_pin_disable,
        crate::api::pin::api_pin_verify,
        // Fingerprint
        crate::api::fingerprint::api_fingerprint_enroll_request,
        crate::api::fingerprint::api_fingerprint_debug_ping,
        crate::api::fingerprint::api_fingerprint_start,
        crate::api::fingerprint::api_fingerprint_stop,
        crate::api::fingerprint::api_fingerprint_health,
        crate::api::fingerprint::api_fingerprint_is_ready,
        crate::api::fingerprint::api_fingerprint_reload_templates,
        crate::api::fingerprint::api_fingerprint_retry_device,
        // Fingerprint status
        crate::api::fingerprint_status_get,
        // Logs
        crate::api::logs::api_logs_get_recent,
        crate::api::logs::api_logs_get_errors,
        crate::api::logs::api_logs_search_by_error_id,
        crate::api::logs::api_logs_get_stats,
        crate::api::logs::api_logs_clear_old,
        // Financial
        crate::api::financial::api_transaction_create,
        crate::api::financial::api_transaction_notes,
        crate::api::financial::api_transaction_note_counts,
        crate::api::financial::api_transaction_note_add,
        crate::api::financial::api_transaction_get,
        crate::api::financial::api_transaction_returns,
        crate::api::finance_reset::api_finance_reset_summary,
        crate::api::finance_reset::api_finance_reset_verify_pin,
        crate::api::finance_reset::api_finance_export_all,
        crate::api::finance_reset::api_finance_reset,
        crate::api::finance_reset::api_finance_data_since,
        crate::api::clock::api_clock_check,
        crate::api::clock::api_clock_trust_now,
        crate::api::clock::api_clock_warning_ignored,
        crate::api::clock::api_clock_check_set_enabled,
        crate::api::clock::api_clock_open_settings,
        crate::api::clock::api_clock_confirm_correct,
        crate::api::financial::api_transaction_list,
        crate::api::financial::api_transaction_summary,
        crate::api::financial::api_transaction_update,
        crate::api::financial::api_transaction_delete,
        crate::api::financial::api_transaction_correct_details,
        crate::api::financial::api_transaction_reversal_undo_state,
        crate::api::financial::api_transaction_undo_reversal,
        crate::api::financial::api_payment_method_list,
        crate::api::financial::api_payment_method_create,
        crate::api::financial::api_payment_method_update,
        crate::api::financial::api_payment_method_delete,
        crate::api::financial::api_income_category_list,
        crate::api::financial::api_income_category_create,
        crate::api::financial::api_income_category_update,
        crate::api::financial::api_income_category_delete,
        crate::api::financial::api_expense_category_list,
        crate::api::financial::api_expense_category_create,
        crate::api::financial::api_expense_category_update,
        crate::api::financial::api_expense_category_delete,
        crate::api::financial::api_financial_revenue_summary,
        crate::api::financial::api_financial_payment_status,
        // Sync
        crate::api::sync::api_sync_trigger,
        crate::api::sync::api_sync_resend_all,
        crate::api::sync::api_sync_status,
        crate::api::sync::api_sync_test_connection,
        crate::api::sync::api_sync_config_get,
        crate::api::sync::api_sync_config_update,
        // Access-control device
        crate::api::device::api_device_config_get,
        crate::api::device::api_device_config_update,
        crate::api::device::api_device_test_connection,
        crate::api::device::api_device_activity_log,
        crate::api::device::api_device_listener_port,
        crate::api::device::api_device_host_ip,
        crate::api::device::api_device_raw_capture_start,
        crate::api::device::api_device_raw_capture_stop,
        crate::api::device::api_device_raw_capture_running,
        crate::api::device_access::api_device_enroll_request,
        crate::api::device_access::api_device_grant_access_methods,
        crate::api::device_access::api_device_list_credentials,
        crate::api::device_access::api_device_remove_credential,
        crate::api::device_access::api_device_drift_list,
        crate::api::device_access::api_device_drift_dismiss,
        crate::api::device_access::api_device_cancel_enrollment,
        crate::api::device_access::api_device_clear_queue,
        crate::api::device_access::api_device_set_sync_paused,
        crate::api::device_access::api_device_blocked_subjects,
        crate::api::device_access::api_device_retry_subject,
        crate::api::device_access::api_device_enrolled_subject_ids,
        crate::api::device_access::api_device_biometric_summary,
        crate::api::device_access::api_staff_biometric_counts,
        crate::api::device_access::api_device_subject_snapshot,
        crate::api::device_access::api_device_sync_subject,
        crate::api::device_access::api_device_reconcile,
        crate::api::device_access::api_device_read_roster,
        crate::api::device_access::api_device_reconcile_lists,
        crate::api::device_access::api_device_on_device_subject_ids,
        crate::api::device_access::api_device_link_subject,
        crate::api::device_access::api_device_unlink_subject,
        crate::api::device_access::api_device_unlock_door,
        crate::api::device_access::api_device_door_log,
        crate::api::dsf881::api_dsf881_terminals_list,
        crate::api::dsf881::api_dsf881_terminal_save,
        crate::api::dsf881::api_dsf881_terminal_remove,
        crate::api::dsf881::api_dsf881_terminal_test,
        crate::api::dsf881::api_dsf881_subject_access,
        crate::api::dsf881::api_dsf881_subject_photo,
        crate::api::dsf881::api_dsf881_enroll,
        crate::api::dsf881::api_dsf881_set_value,
        crate::api::dsf881::api_dsf881_remove_credential,
        crate::api::dsf881::api_dsf881_resync_subject,
        crate::api::dsf881::api_dsf881_set_enroll_default,
        crate::api::dsf881::api_dsf881_load_terminal,
        crate::api::dsf881::api_dsf881_unlock,
        crate::api::dsf881::api_dsf881_audit,
        crate::api::dsf881::api_dsf881_remove_unlinked,
        crate::api::dsf881::api_dsf881_remove_stray,
        crate::api::dsf881::api_dsf881_pending_removals,
        crate::api::dsf881::api_day_pass_settings_get,
        crate::api::dsf881::api_day_pass_settings_set,
        // Health Metrics
        crate::api::health_metrics::api_health_metric_create,
        crate::api::health_metrics::api_health_metric_get_history,
        crate::api::health_metrics::api_health_metric_get_latest,
        crate::api::health_metrics::api_health_metric_standard_list,
        crate::api::health_metrics::api_health_metric_standard_create,
        crate::api::health_metrics::api_health_metric_standard_update,
        crate::api::health_metrics::api_health_metric_should_remind,
        crate::api::health_metrics::api_health_metric_members_due_for_reminder,
        // Staff
        crate::api::staff::api_staff_list,
        crate::api::staff::api_staff_count,
        crate::api::staff::api_staff_get_by_id,
        crate::api::staff::api_staff_create,
        crate::api::staff::api_staff_update,
      crate::api::staff::api_staff_set_status,
        crate::api::staff::api_staff_delete,
        crate::api::staff::api_staff_attendance_record_scan,
        crate::api::staff::api_staff_attendance_list_by_staff_and_range,
        crate::api::staff::api_staff_attendance_list_by_date,
        crate::api::staff::api_staff_attendance_days_in_range,
        // SMS
        crate::api::sms::api_sms_config_get,
        crate::api::sms::api_sms_config_update,
        crate::api::sms::api_sms_send_single,
        crate::api::sms::api_sms_send_bulk,
        crate::api::sms::api_sms_send_personalized,
        crate::api::sms::api_sms_history,
        crate::api::sms::api_sms_refresh_statuses,
        crate::api::sms::api_sms_renewal_candidates,
        crate::api::sms::api_sms_service_reminder_days_list,
        crate::api::sms::api_sms_service_reminder_days_set,
        crate::api::sms::api_sms_send_renewal_to_members,
        crate::api::sms::api_sms_send_registration_welcome,
        crate::api::sms::api_sms_send_renewal_thank_you,
        crate::api::sms::api_sms_send_measurement_progress,
      crate::api::sms::api_sms_outreach_config_get,
      crate::api::sms::api_sms_outreach_config_update,
      crate::api::sms::api_sms_outreach_candidates,
      crate::api::sms::api_sms_outreach_send,
      crate::api::sms::api_sms_prospect_config_get,
      crate::api::sms::api_sms_prospect_config_update,
      crate::api::sms::api_sms_prospect_candidates,
      crate::api::sms::api_sms_prospect_send,
        // Multi-role Users & Auth
        crate::api::user::api_user_list,
        crate::api::user::api_user_login_accounts,
        crate::api::user::api_user_list_all_root,
        crate::api::user::api_user_get_by_id,
        crate::api::user::api_user_create,
        crate::api::user::api_user_update,
        crate::api::user::api_user_update_root,
        crate::api::user::api_user_set_sign_in_allowed,
        crate::api::settings::api_finance_start_date_get,
        crate::api::settings::api_finance_start_date_set,
        crate::api::payroll::api_payroll_paid,
        crate::api::payroll::api_payroll_collect_paid,
        crate::api::online_payment::api_online_payments,
        crate::api::online_payment::api_online_payments_waiting,
        crate::api::online_payment::api_online_payments_collect,
        crate::api::online_payment::api_online_payment_apply,
        crate::api::online_payment::api_online_payment_reject,
        crate::api::online_payment::api_online_payment_refunded,
        crate::api::user::api_user_delete,
        crate::api::user::api_user_authenticate,
      crate::api::user::api_user_sign_out,
      crate::api::audit::api_audit_log_list,
      crate::api::audit::api_audit_log_facets,
      crate::api::audit::api_audit_note,
        crate::api::user::api_user_update_self,
        crate::api::user::api_session_permissions,
        crate::api::user::api_user_permissions_get,
        crate::api::user::api_user_permissions_set,
        crate::api::user::api_permission_catalog,
        // Additional Services & Subscriptions
        crate::api::additional_service::api_additional_service_list,
        crate::api::additional_service::api_additional_service_get,
        crate::api::additional_service::api_additional_service_create,
        crate::api::additional_service::api_additional_service_update,
        crate::api::additional_service::api_additional_service_delete,
        crate::api::people::api_staff_role_list,
        crate::api::people::api_staff_trainers,
        crate::api::people::api_staff_active_people,
        crate::api::people::api_member_trainer_get,
        crate::api::people::api_member_trainer_set,
        crate::api::people::api_member_trainer_lock,
        crate::api::people::api_catalog_usage,
        crate::api::freeze::api_freeze_check,
        crate::api::analytics::api_analytics_dashboard,
        crate::api::analytics::api_analytics_people,
        crate::api::freeze::api_freeze_history,
        crate::api::freeze::api_freeze_rule_get,
        crate::api::freeze::api_freeze_rule_set,
        crate::api::additional_service::api_member_subscription_set_trainer,
        crate::api::additional_service::api_member_addon_badges,
        crate::api::additional_service::api_member_subscription_list,
        crate::api::additional_service::api_member_subscription_create,
        crate::api::additional_service::api_member_subscription_renew,
        crate::api::additional_service::api_member_subscription_freeze,
        crate::api::additional_service::api_member_subscription_unfreeze,
        crate::api::additional_service::api_member_subscription_cancel,
        // Service Usage & Daily Passes
        crate::api::service_usage::api_usage_service_list,
        crate::api::service_usage::api_usage_service_get,
        crate::api::service_usage::api_usage_service_create,
        crate::api::service_usage::api_usage_service_update,
        crate::api::service_usage::api_usage_service_delete,
        crate::api::service_usage::api_service_usage_record,
        crate::api::service_usage::api_service_usage_record_visit,
        crate::api::service_usage::api_service_usage_door_pass,
        crate::api::service_usage::api_service_usage_list,
        crate::api::service_usage::api_service_usage_totals,
        crate::api::service_usage::api_service_usage_stats,
        // Inventory
        crate::api::inventory::api_inventory_items,
        crate::api::inventory::api_inventory_holders,
        crate::api::inventory::api_inventory_holdings,
        crate::api::inventory::api_inventory_assignments,
        crate::api::inventory::api_inventory_pending_count,
        crate::api::inventory::api_inventory_counts,
        crate::api::inventory::api_inventory_movements,
        crate::api::inventory::api_inventory_sales,
        crate::api::inventory::api_inventory_verify,
        crate::api::inventory::api_inventory_item_create,
        crate::api::inventory::api_inventory_item_update,
        crate::api::inventory::api_inventory_add_stock,
        crate::api::inventory::api_inventory_adjust,
        crate::api::inventory::api_inventory_assign,
        crate::api::inventory::api_inventory_transfer,
        crate::api::inventory::api_inventory_respond,
        crate::api::inventory::api_inventory_cancel,
        crate::api::inventory::api_inventory_return,
        crate::api::inventory::api_inventory_report,
        crate::api::inventory::api_inventory_void,
        crate::api::inventory::api_inventory_movement_delete,
        crate::api::inventory::api_inventory_item_delete,
        // Discounts
        crate::api::discount::api_discount_list,
        crate::api::discount::api_discount_get_by_id,
        crate::api::discount::api_discount_get_by_code,
        crate::api::discount::api_discount_create,
        crate::api::discount::api_discount_update,
        crate::api::discount::api_discount_delete,
        crate::api::discount::api_discount_usage,
        crate::api::discount::api_discount_get_for_target,
        crate::api::discount::api_discount_calculate,
        // Finance Cuts
        crate::api::finance_cut::api_finance_cut_list,
        crate::api::finance_cut::api_finance_cut_get_active,
        crate::api::finance_cut::api_finance_cut_get_by_id,
        crate::api::finance_cut::api_finance_cut_create,
        crate::api::finance_cut::api_finance_cut_update,
        crate::api::finance_cut::api_finance_cut_toggle_active,
        crate::api::finance_cut::api_finance_cut_delete,
        crate::api::finance_cut::api_finance_cut_calculate,
        // Schedules & Timetable
        crate::api::schedule::api_schedule_list,
        crate::api::schedule::api_schedule_get,
        crate::api::schedule::api_schedule_get_main,
        crate::api::schedule::api_schedule_create,
        crate::api::schedule::api_schedule_update,
        crate::api::schedule::api_schedule_set_main,
        crate::api::schedule::api_schedule_delete,
        crate::api::schedule::api_schedule_duplicate,
        crate::api::schedule::api_schedule_item_list,
        crate::api::schedule::api_schedule_item_create,
        crate::api::schedule::api_schedule_item_update,
        crate::api::schedule::api_schedule_item_delete,
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
