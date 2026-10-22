# Member CRUD API Documentation

## 🎯 Overview

The Member CRUD system has been successfully implemented following the existing service pattern. This includes:

- **Repository Layer**: Database operations with advanced search/filter/sort
- **Service Layer**: Business logic, validation, and DTOs
- **API Layer**: Tauri commands for frontend integration
- **Frontend Types**: TypeScript definitions for seamless integration

## 📋 Database Schema

The member table includes:

```sql
- id (Primary Key)
- full_name (Required)
- phone_number (Required, Unique)
- email (Optional)
- service_id (Foreign Key to service table)
- subscription_start_date (Auto-calculated)
- subscription_end_date (Auto-calculated from service period)
- subscription_used_count (Tracks usage for limited plans)
- status (pending/active/inactive/suspended)
- Plus: profile_image_url, fingerprint_template, frozen fields, etc.
```

## 🧪 Testing Commands

Test these commands in your app's developer console (open with F12):

### 1. Create a Member

```javascript
// First, make sure you have at least one active service
await invoke("api_service_list", {});

// Create a new member
await invoke("api_member_create", {
  input: {
    full_name: "John Doe",
    service_id: 1, // Use an existing service ID from above
    phone_number: "+251911123456",
    email: "john@example.com",
    // status defaults to "pending" if not provided
  },
});
```

### 2. List Members with Advanced Features

```javascript
// Basic list (all members)
await invoke("api_member_list", {});

// Search by name or phone
await invoke("api_member_list", {
  params: {
    search: "John",
  },
});

// Filter by service
await invoke("api_member_list", {
  params: {
    service_filter: 1,
  },
});

// Filter by status
await invoke("api_member_list", {
  params: {
    status_filter: "active",
  },
});

// Sort by due date (days left)
await invoke("api_member_list", {
  params: {
    sort_by: "due",
    sort_order: "asc", // or "desc"
  },
});

// Combine multiple filters
await invoke("api_member_list", {
  params: {
    search: "John",
    status_filter: "active",
    sort_by: "name",
    sort_order: "asc",
    limit: 10,
    offset: 0,
  },
});
```

### 3. Get Member by ID

```javascript
// Get full member details
await invoke("api_member_get_by_id", { id: 1 });
```

### 4. Update Member

```javascript
await invoke("api_member_update", {
  id: 1,
  input: {
    full_name: "John Smith", // Updated name
    service_id: 2, // Change service (recalculates subscription dates)
    phone_number: "+251911123456",
    email: "johnsmith@example.com",
    status: "active",
  },
});
```

### 5. Delete Member

```javascript
// This will also delete associated attendance records
await invoke("api_member_delete", { id: 1 });
```

## 🔍 Advanced Features

### Search Functionality

- Search across: member name, phone number, or member ID
- Case-insensitive partial matching
- Example: searching "john" finds "John Doe", "Johnson", etc.

### Filtering Options

- **service_filter**: Show only members of a specific service
- **status_filter**: Show only members with specific status (pending/active/inactive/suspended)

### Sorting Options

- **start_date**: Sort by subscription start date
- **name**: Sort by member name alphabetically
- **due**: Sort by days left (calculated field)
- **id**: Sort by member ID
- Add `sort_order: "desc"` for descending order

### Automatic Features

- **Phone Validation**: Ensures proper phone number format
- **Email Validation**: Validates email format if provided
- **Subscription Auto-calculation**:
  - `subscription_start_date` = current timestamp
  - `subscription_end_date` = start + service.period days
- **Days Left Calculation**:
  - For unlimited services: `days_until_end`
  - For limited services: `min(days_until_end, remaining_usage_count)`

## 🎨 Frontend Integration Guide

### Import Types and Functions

```typescript
import {
  memberCreate,
  memberList,
  memberGetById,
  memberUpdate,
  memberDelete,
  type MemberDto,
  type MemberSummaryDto,
  type CreateMemberInput,
  type UpdateMemberInput,
  type MemberListParams,
} from "./api/tauri";
```

### Example React Component Usage

```typescript
// In your component
const [members, setMembers] = useState<MemberSummaryDto[]>([]);
const [loading, setLoading] = useState(false);

// Load members
const loadMembers = async () => {
  setLoading(true);
  try {
    const result = await memberList({
      sort_by: "due",
      sort_order: "asc",
      limit: 50,
    });
    setMembers(result);
  } catch (error) {
    console.error("Failed to load members:", error);
  } finally {
    setLoading(false);
  }
};

// Create member
const handleCreateMember = async (input: CreateMemberInput) => {
  try {
    await memberCreate(input);
    loadMembers(); // Refresh list
  } catch (error) {
    console.error("Failed to create member:", error);
  }
};
```

## 🚀 What's Next

The member CRUD system is now fully functional and ready for frontend integration. Key next steps:

1. **Create Member Management UI**: Build pages similar to ServicesPage for member management
2. **Member Cards/List**: Display members with search/filter controls
3. **Member Form Modal**: Create/edit member form with service selection
4. **Status Management**: UI for changing member status
5. **Subscription Engine**: Implement automatic status transitions based on dates

## 🔧 Error Handling

The API returns structured errors:

```typescript
// Validation errors
{
  "type": "Validation",
  "message": "phone number already exists"
}

// Not found errors
{
  "type": "NotFound"
}

// Conflict errors
{
  "type": "Conflict",
  "message": "phone number already exists"
}
```

## 📊 Performance Notes

- Database queries are optimized with proper indexes
- List operations support pagination (`limit`/`offset`)
- Search uses efficient LIKE queries with indexes
- Days left calculation is done in Rust for performance

The member system is production-ready and follows all the patterns established in your service implementation! 🎉

## 🔄 Status Management System

The status management system handles both **automatic** and **manual** member status transitions.

### **Automatic Transitions**

Runs automatically when the app starts and transitions members based on business rules:

- `active → inactive`: When days left ≤ 0
- `frozen → active`: When freeze expires AND member still has days left AND subscription active
- `frozen → inactive`: When freeze expires AND (days left ≤ 0 OR subscription not active)

### **Manual Status Transitions**

#### 1. Trigger Status Engine Manually

```javascript
// Run the automatic status engine manually
const result = await __TAURI__.core.invoke("api_trigger_status_engine");
console.log("Status engine result:", result);
// Returns: { transitions_processed: 2, members_updated: 2, errors: [] }
```

#### 2. Activate Pending Member

```javascript
// Activate a pending member (requires service assignment first)
const activatedMember = await __TAURI__.core.invoke(
  "api_activate_pending_member",
  {
    member_id: 1,
    input: {
      subscription_start_date: "2024-01-01T00:00:00Z",
    },
  }
);
console.log("Activated member:", activatedMember);
```

#### 3. Freeze Active Member

```javascript
// Freeze an active member
const frozenMember = await __TAURI__.core.invoke("api_freeze_member", {
  member_id: 1,
  input: {
    freeze_duration_days: 30,
    reason: "Member requested freeze for vacation",
  },
});
console.log("Frozen member:", frozenMember);
```

#### 4. Unfreeze Member

```javascript
// Unfreeze a member (with subscription extension)
const unfrozenMember = await __TAURI__.core.invoke("api_unfreeze_member", {
  member_id: 1,
  input: {
    extend_subscription: true, // Extends subscription by actual frozen days
  },
});
console.log("Unfrozen member:", unfrozenMember);

// Unfreeze without extending subscription
const unfrozenMember2 = await __TAURI__.core.invoke("api_unfreeze_member", {
  member_id: 1,
  input: {
    extend_subscription: false,
  },
});
```

#### 5. Deactivate Member

```javascript
// Deactivate any member (cancel subscription)
const deactivatedMember = await __TAURI__.core.invoke("api_deactivate_member", {
  member_id: 1,
  input: {
    reason: "Member requested cancellation",
  },
});
console.log("Deactivated member:", deactivatedMember);
```

#### 6. Reactivate Member

```javascript
// Reactivate inactive member with new service
const reactivatedMember = await __TAURI__.core.invoke("api_reactivate_member", {
  member_id: 1,
  input: {
    new_service_id: 2, // Use existing service ID
    subscription_start_date: "2024-01-01T00:00:00Z",
  },
});
console.log("Reactivated member:", reactivatedMember);
```

### **Status Transition Rules**

#### Valid Manual Transitions:

- **pending → active**: Member must have service assigned
- **active → frozen**: Set freeze duration (1-365 days) and reason
- **frozen → active**: Can extend subscription by frozen days
- **any → inactive**: Cancel subscription
- **inactive → active**: Assign new service and subscription dates

#### Automatic Validation:

- ✅ **Service Validation**: Service must exist and be active
- ✅ **Status Rules**: Only valid transitions allowed
- ✅ **Date Validation**: Proper subscription date calculations
- ✅ **Freeze Validation**: Duration limits and reason requirements
- ✅ **Data Integrity**: Automatic cleanup of freeze fields

### **Testing Workflow**

```javascript
// 1. Create a member first
const member = await __TAURI__.core.invoke("api_member_create", {
  input: {
    full_name: "Test User",
    service_id: 1,
    phone_number: "+251911999999",
  },
});

// 2. Activate the pending member
const activated = await __TAURI__.core.invoke("api_activate_pending_member", {
  member_id: member.id,
  input: {
    subscription_start_date: "2024-01-01T00:00:00Z",
  },
});

// 3. Freeze the member
const frozen = await __TAURI__.core.invoke("api_freeze_member", {
  member_id: member.id,
  input: {
    freeze_duration_days: 15,
    reason: "Testing freeze functionality",
  },
});

// 4. Unfreeze and extend subscription
const unfrozen = await __TAURI__.core.invoke("api_unfreeze_member", {
  member_id: member.id,
  input: {
    extend_subscription: true,
  },
});

// 5. Check final status
const finalMember = await __TAURI__.core.invoke("api_member_get_by_id", {
  id: member.id,
});
console.log("Final member state:", finalMember);
```

### **Status Engine Logs**

When the app starts, you'll see logs like:

```
[INFO] Running automatic status transitions on startup...
[INFO] Status engine completed: 3 transitions processed, 3 members updated
```

The status management system is now fully operational with robust validation and error handling! 🚀
