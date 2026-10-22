# Potential Customers - Debug Logging Guide

## Summary of Changes

Added comprehensive debug logging throughout the potential customer fetch and storage pipeline to help diagnose the foreign key constraint issue.

## Log Tags and What They Track

### `[PC-FETCH]` - Cloud Fetch Phase
- **Location**: `src-tauri/src/service/potential_customer.rs` - `fetch_from_cloud()`
- **What it logs**:
  - Number of customers fetched from cloud
  - Each customer: `cloud_id`, `name`, `service_id`
- **Example**:
  ```
  [PC-FETCH] Successfully fetched 3 potential customers from cloud
  [PC-FETCH] Customer 0: cloud_id=5, name='John Doe', service_id=Some(2)
  [PC-FETCH] Customer 1: cloud_id=6, name='Jane Smith', service_id=Some(3)
  ```

### `[PC-STORE]` - Storage Phase
- **Location**: `src-tauri/src/service/potential_customer.rs` - `store_potential_customers()`
- **What it logs**:
  - Total customers to store
  - For each customer: whether it's new or existing
  - Success or failure of each insert/update
  - Final count of stored/updated customers
- **Example**:
  ```
  [PC-STORE] Starting to store 3 potential customers
  [PC-STORE] Processing customer 0: cloud_id=5, name='John Doe', service_id=Some(2)
  [PC-STORE] Customer 5 is new, inserting...
  [PC-STORE] Successfully inserted customer 5: local_id=1
  [PC-STORE] Completed storing potential customers: stored_count=3
  ```

### `[PC-INSERT]` - Insert Operation
- **Location**: `src-tauri/src/repository/potential_customer.rs` - `insert_potential_customer()`
- **What it logs**:
  - Initial attempt to insert with service_id
  - If it fails: the exact error message
  - If retried: which fallback was used (no column, FK constraint)
  - Success with local record ID
- **Example**:
  ```
  [PC-INSERT] Starting insert for cloud_id=5, name='John Doe', service_id=Some(2)
  [PC-INSERT] Initial insert succeeded for cloud_id=5
  
  OR (if failure occurs)
  
  [PC-INSERT] Starting insert for cloud_id=5, name='John Doe', service_id=Some(2)
  [PC-INSERT] Initial insert failed for cloud_id=5: FOREIGN KEY constraint failed...
  [PC-INSERT] FOREIGN KEY constraint failed for service_id=2, inserting without service reference for cloud_id=5
  ```

### `[PC-UPDATE]` - Update Operation
- **Location**: `src-tauri/src/repository/potential_customer.rs` - `update_potential_customer()`
- **What it logs**:
  - Initial attempt with service_id
  - If it fails: the exact error message
  - If retried: which fallback was used
  - Success with rows affected
- **Example**:
  ```
  [PC-UPDATE] Starting update for id=1, service_id=Some(2)
  [PC-UPDATE] Initial update failed for id=1: FOREIGN KEY constraint failed...
  [PC-UPDATE] FOREIGN KEY constraint failed for service_id=2, retrying without service reference for id=1
  [PC-UPDATE] Retry succeeded for id=1: rows_affected=1
  ```

## How to View Logs

### During Development (Running with `cargo tauri dev`)
Logs will appear in:
- The terminal/console where you ran `cargo tauri dev`
- The Tauri developer console (Right-click → Inspect Element)

### When Debugging
1. Open the app
2. Click to fetch potential customers (or wait for background job at 5-minute interval)
3. Look for log messages with the tags above
4. Check the sequence:
   - `[PC-FETCH]` should appear first
   - `[PC-STORE]` should follow
   - `[PC-INSERT]` or `[PC-UPDATE]` should show the database operations

## Expected Log Flow - Success Case

```
[PC-FETCH] Successfully fetched 2 potential customers from cloud
[PC-FETCH] Customer 0: cloud_id=123, name='Alice Johnson', service_id=Some(1)
[PC-FETCH] Customer 1: cloud_id=124, name='Bob Wilson', service_id=Some(2)

[PC-STORE] Starting to store 2 potential customers
[PC-STORE] Processing customer 0: cloud_id=123, name='Alice Johnson', service_id=Some(1)
[PC-STORE] Customer 123 is new, inserting...
[PC-INSERT] Starting insert for cloud_id=123, name='Alice Johnson', service_id=Some(1)
[PC-INSERT] Initial insert succeeded for cloud_id=123
[PC-STORE] Successfully inserted customer 123: local_id=1
[PC-STORE] Processing customer 1: cloud_id=124, name='Bob Wilson', service_id=Some(2)
[PC-STORE] Customer 124 is new, inserting...
[PC-INSERT] Starting insert for cloud_id=124, name='Bob Wilson', service_id=Some(2)
[PC-INSERT] Initial insert succeeded for cloud_id=124
[PC-STORE] Successfully inserted customer 124: local_id=2
[PC-STORE] Completed storing potential customers: stored_count=2
```

## Expected Log Flow - With Foreign Key Recovery

```
[PC-FETCH] Successfully fetched 1 potential customers from cloud
[PC-FETCH] Customer 0: cloud_id=125, name='Charlie Brown', service_id=Some(99)

[PC-STORE] Starting to store 1 potential customers
[PC-STORE] Processing customer 0: cloud_id=125, name='Charlie Brown', service_id=Some(99)
[PC-STORE] Customer 125 is new, inserting...
[PC-INSERT] Starting insert for cloud_id=125, name='Charlie Brown', service_id=Some(99)
[PC-INSERT] Initial insert failed for cloud_id=125: FOREIGN KEY constraint failed...
[PC-INSERT] FOREIGN KEY constraint failed for service_id=99, inserting without service reference for cloud_id=125
[PC-STORE] Successfully inserted customer 125: local_id=3
[PC-STORE] Completed storing potential customers: stored_count=1
```

## Troubleshooting

### If you see `[PC-FETCH]` but no `[PC-STORE]`
- Network fetch succeeded
- Check if the response JSON is being parsed correctly
- Look for parse errors in the logs

### If you see `[PC-STORE]` but no `[PC-INSERT]`
- The service layer failed before calling the repository
- Check for validation or database lookup errors

### If you see `[PC-INSERT] Initial insert failed` but NO retry log
- An error occurred that wasn't handled by our fallbacks
- Look at the error message in the log to understand what happened
- This might indicate a new type of error we need to handle

### If you see FOREIGN KEY errors but customer isn't stored
- The service_id column might not exist
- You might have hit a different type of database error
- The fallback logic might not be working

## Next Steps After Collecting Logs

1. Run the fetch operation (manual or background)
2. Check the logs for the sequence above
3. Share the logs with the error messages
4. We can determine if:
   - The foreign key constraint is being caught correctly
   - The fallback to NULL is working
   - There's a different error we haven't accounted for



