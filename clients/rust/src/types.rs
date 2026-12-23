//! Generated types from CSIL specification

#![allow(clippy::large_enum_variant)]

/// Returned by a generated `validate` method when a field violates one of its
/// CSIL constraints. `field` names the offending field; `message` explains.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationError {
    pub field: String,
    pub message: String,
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "validation failed for `{}`: {}",
            self.field, self.message
        )
    }
}

impl std::error::Error for ValidationError {}

pub type HouseID = String;

pub type MemberID = String;

pub type RoleID = String;

pub type SkillID = String;

pub type GroupID = String;

pub type ProjectID = String;

pub type EventID = String;

pub type TaskID = String;

pub type CommentID = String;

pub type ShareID = String;

pub type TrustedDomainID = String;

pub type MemberAuditID = String;

pub type MilestoneID = String;

pub type NotificationID = String;

pub type NotificationEventID = String;

pub type CliSessionID = String;

/// TaskStatus variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskStatus {
    Open,
    InProgress,
    Done,
    Cancelled,
}

/// TargetType variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetType {
    Event,
    Task,
    Project,
}

/// AccessLevel variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessLevel {
    None,
    Read,
    Edit,
    Full,
}

/// GranteeType variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GranteeType {
    Member,
    Group,
}

/// ResourceType variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceType {
    Event,
    Task,
    House,
}

/// ProjectStatus variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectStatus {
    Active,
    Archived,
}

/// DependencyNodeType variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DependencyNodeType {
    Task,
    Project,
}

/// RecurrenceFreq variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecurrenceFreq {
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Quarterly,
    Yearly,
}

/// MilestoneState variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MilestoneState {
    Done,
    Current,
    Future,
}

/// CliLoginStatus variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CliLoginStatus {
    Pending,
    Denied,
    Expired,
    Complete,
}

/// SessionKind variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionKind {
    Cli,
    Browser,
}

/// TaskState variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskState {
    Open,
    Closed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct House {
    pub house_id: HouseID,
    /// constraint: size in 1..=256
    pub name: String,
    pub description: Option<String>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl House {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.name;
            if v.is_empty() || v.len() > 256usize {
                return Err(ValidationError {
                    field: "name".to_string(),
                    message: "length must be in 1..=256".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub member_id: MemberID,
    pub house_id: HouseID,
    pub linkkeys_domain: String,
    pub linkkeys_user_id: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub handle: Option<String>,
    pub cached_public_key: Option<Vec<u8>>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
    pub last_seen_at: Option<time::OffsetDateTime>,
    pub deactivated_at: Option<time::OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrustedDomain {
    pub trusted_domain_id: TrustedDomainID,
    pub house_id: HouseID,
    pub domain: String,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Role {
    pub role_id: RoleID,
    pub house_id: HouseID,
    /// constraint: size in 1..=128
    pub name: String,
    pub description: Option<String>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Role {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.name;
            if v.is_empty() || v.len() > 128usize {
                return Err(ValidationError {
                    field: "name".to_string(),
                    message: "length must be in 1..=128".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberRole {
    pub member_id: MemberID,
    pub role_id: RoleID,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberAudit {
    pub audit_id: MemberAuditID,
    pub house_id: HouseID,
    pub subject_member_id: MemberID,
    pub actor_member_id: Option<MemberID>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub detail: Option<String>,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skill {
    pub skill_id: SkillID,
    pub house_id: HouseID,
    /// constraint: size in 1..=256
    pub name: String,
    pub description: Option<String>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Skill {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.name;
            if v.is_empty() || v.len() > 256usize {
                return Err(ValidationError {
                    field: "name".to_string(),
                    message: "length must be in 1..=256".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberSkill {
    pub member_id: MemberID,
    pub skill_id: SkillID,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupSkill {
    pub group_id: GroupID,
    pub skill_id: SkillID,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub group_id: GroupID,
    pub house_id: HouseID,
    /// constraint: size in 1..=256
    pub name: String,
    pub description: Option<String>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Group {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.name;
            if v.is_empty() || v.len() > 256usize {
                return Err(ValidationError {
                    field: "name".to_string(),
                    message: "length must be in 1..=256".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupMember {
    pub group_id: GroupID,
    pub member_id: MemberID,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub project_id: ProjectID,
    pub house_id: HouseID,
    /// constraint: size in 1..=256
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    /// default: "active"
    pub status: Option<ProjectStatus>,
    /// default: "read"
    pub visibility: Option<AccessLevel>,
    pub created_by_member_id: Option<MemberID>,
    pub personal: Option<bool>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Project {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.name;
            if v.is_empty() || v.len() > 256usize {
                return Err(ValidationError {
                    field: "name".to_string(),
                    message: "length must be in 1..=256".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectTask {
    pub project_id: ProjectID,
    pub task_id: TaskID,
    pub position: i64,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectMember {
    pub project_id: ProjectID,
    pub member_id: MemberID,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectOwner {
    pub project_id: ProjectID,
    pub member_id: MemberID,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Milestone {
    pub milestone_id: MilestoneID,
    pub project_id: ProjectID,
    /// constraint: size in 1..=256
    pub label: String,
    pub when_label: String,
    pub state: MilestoneState,
    pub position: i64,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Milestone {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.label;
            if v.is_empty() || v.len() > 256usize {
                return Err(ValidationError {
                    field: "label".to_string(),
                    message: "length must be in 1..=256".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub event_id: EventID,
    pub house_id: HouseID,
    pub owner_member_id: MemberID,
    /// constraint: size in 1..=512
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: Option<time::OffsetDateTime>,
    pub ends_at: Option<time::OffsetDateTime>,
    /// default: false
    pub all_day: Option<bool>,
    pub timezone: Option<String>,
    pub recurrence_rule: Option<String>,
    pub recurrence_freq: Option<RecurrenceFreq>,
    pub clear_recurrence: Option<bool>,
    /// default: 1
    pub recurrence_interval: Option<i64>,
    pub recurrence_by_weekday: Option<Vec<i64>>,
    pub recurrence_by_setpos: Option<i64>,
    pub next_recurrence_at: Option<time::OffsetDateTime>,
    pub recurrence_root_event_id: Option<EventID>,
    pub calendar_state: Option<String>,
    pub revision: Option<u64>,
    pub proposed_by_member_id: Option<MemberID>,
    pub publication_error: Option<String>,
    pub edit_pending_member_id: Option<MemberID>,
    pub calendar_unbound: Option<bool>,
    pub edit_scope: Option<String>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Event {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.title;
            if v.is_empty() || v.len() > 512usize {
                return Err(ValidationError {
                    field: "title".to_string(),
                    message: "length must be in 1..=512".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub task_id: TaskID,
    pub house_id: HouseID,
    pub owner_member_id: MemberID,
    pub assignees: Option<Vec<MemberID>>,
    pub assigned_to_skill_id: Option<SkillID>,
    pub parent_task_id: Option<TaskID>,
    /// default: "read"
    pub visibility: Option<AccessLevel>,
    /// constraint: size in 1..=512
    pub title: String,
    pub description: Option<String>,
    /// default: "open"
    pub status: Option<TaskStatus>,
    pub due_at: Option<time::OffsetDateTime>,
    pub tag: Option<String>,
    pub estimate_minutes: Option<u64>,
    pub recurrence_freq: Option<RecurrenceFreq>,
    pub clear_recurrence: Option<bool>,
    /// default: 1
    pub recurrence_interval: Option<i64>,
    pub recurrence_by_weekday: Option<Vec<i64>>,
    pub recurrence_by_setpos: Option<i64>,
    pub next_recurrence_at: Option<time::OffsetDateTime>,
    pub recurrence_root_task_id: Option<TaskID>,
    pub deleted_at: Option<time::OffsetDateTime>,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Task {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.title;
            if v.is_empty() || v.len() > 512usize {
                return Err(ValidationError {
                    field: "title".to_string(),
                    message: "length must be in 1..=512".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub comment_id: CommentID,
    pub house_id: HouseID,
    pub member_id: MemberID,
    pub target_type: TargetType,
    pub target_id: String,
    /// constraint: size in 1..=10000
    pub body: String,
    pub created_at: time::OffsetDateTime,
    pub updated_at: time::OffsetDateTime,
}

impl Comment {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.body;
            if v.is_empty() || v.len() > 10000usize {
                return Err(ValidationError {
                    field: "body".to_string(),
                    message: "length must be in 1..=10000".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub share_id: ShareID,
    pub house_id: HouseID,
    pub shared_by: MemberID,
    pub linkkeys_domain: String,
    pub linkkeys_user_id: String,
    pub resource_type: ResourceType,
    pub resource_id: String,
    /// default: "read"
    pub access_level: Option<AccessLevel>,
    pub created_at: time::OffsetDateTime,
    pub expires_at: Option<time::OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HouseSummary {
    pub house_id: HouseID,
    pub name: String,
    pub member_id: MemberID,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HouseRoles {
    pub house: HouseID,
    pub member: MemberID,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActAsDelegation {
    pub grant_expires_at: i64,
    pub grant_id: String,
    pub grantee: String,
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Identity {
    pub delegation: Option<ActAsDelegation>,
    pub domain: String,
    pub user_id: String,
    pub display_name: Option<String>,
    pub houses: Vec<HouseRoles>,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoginRequest {
    pub signed_assertion: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BeginBrowserLoginRequest {
    pub login: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BeginBrowserLoginResponse {
    pub action_url: String,
    pub signed_request: String,
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompleteRequest {
    pub encrypted_token: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoginResponse {
    pub token: String,
    pub domain: String,
    pub user_id: String,
    pub display_name: Option<String>,
    pub expires_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliTokenResponse {
    pub token: String,
    pub domain: String,
    pub user_id: String,
    pub display_name: Option<String>,
    pub expires_at: time::OffsetDateTime,
    pub refresh_token: String,
    pub refresh_expires_at: time::OffsetDateTime,
    pub session_id: CliSessionID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BeginCliLoginRequest {
    /// constraint: size in 1..=128
    pub client_name: String,
}

impl BeginCliLoginRequest {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.client_name;
            if v.is_empty() || v.len() > 128usize {
                return Err(ValidationError {
                    field: "client_name".to_string(),
                    message: "length must be in 1..=128".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BeginCliLoginResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_at: time::OffsetDateTime,
    pub interval_seconds: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApproveCliLoginRequest {
    pub user_code: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliLoginRequestInfo {
    pub user_code: String,
    pub client_name: String,
    pub expires_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DenyCliLoginRequest {
    pub user_code: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExchangeCliLoginRequest {
    pub device_code: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExchangeCliLoginResponse {
    pub status: CliLoginStatus,
    pub session: Option<CliTokenResponse>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RefreshSessionRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliSessionSummary {
    pub session_id: CliSessionID,
    pub client_name: String,
    pub created_at: time::OffsetDateTime,
    pub last_used_at: time::OffsetDateTime,
    pub expires_at: time::OffsetDateTime,
    pub revoked_at: Option<time::OffsetDateTime>,
    pub kind: Option<SessionKind>,
    pub current: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CliSessionsResponse {
    pub sessions: Vec<CliSessionSummary>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RevokeSessionRequest {
    pub session_id: CliSessionID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DevUserEntry {
    pub member_id: MemberID,
    pub house_id: HouseID,
    pub house_name: String,
    pub display_name: Option<String>,
    pub linkkeys_domain: Option<String>,
    pub linkkeys_user_id: Option<String>,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DevUsersResponse {
    pub users: Vec<DevUserEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DevLoginRequest {
    pub member_id: MemberID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeResponse {
    pub domain: String,
    pub user_id: String,
    pub display_name: Option<String>,
    pub expires_at: time::OffsetDateTime,
    pub houses: Vec<HouseSummary>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmptyRequest {}

#[derive(Debug, Clone, PartialEq)]
pub struct EmptyResponse {}

#[derive(Debug, Clone, PartialEq)]
pub struct BoolResponse {
    pub value: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HouseListRequest {
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HouseScopedListRequest {
    pub house_id: HouseID,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventListRequest {
    pub house_id: HouseID,
    pub range_start: Option<time::OffsetDateTime>,
    pub range_end: Option<time::OffsetDateTime>,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskListRequest {
    pub house_id: HouseID,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
    pub state: Option<TaskState>,
    pub mine: Option<bool>,
    pub loose: Option<bool>,
    pub due_from: Option<time::OffsetDateTime>,
    pub due_to: Option<time::OffsetDateTime>,
    pub due_before: Option<Vec<time::OffsetDateTime>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskList {
    pub tasks: Vec<Task>,
    pub hidden_count: u64,
    pub total: Option<u64>,
    pub due_counts: Option<Vec<u64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectList {
    pub projects: Vec<Project>,
    pub hidden_count: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberScopedListRequest {
    pub house_id: HouseID,
    pub member_id: MemberID,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectScopedListRequest {
    pub house_id: HouseID,
    pub project_id: ProjectID,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
    pub state: Option<TaskState>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommentListRequest {
    pub target_type: TargetType,
    pub target_id: String,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notification {
    pub notification_id: NotificationID,
    pub house_id: HouseID,
    pub member_id: MemberID,
    pub kind: String,
    pub actor_member_id: Option<MemberID>,
    pub actor_name: String,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub target_title: String,
    pub body: String,
    pub read: bool,
    pub read_at: Option<time::OffsetDateTime>,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotificationListRequest {
    pub house_id: HouseID,
    /// default: false
    pub unread_only: Option<bool>,
    /// default: 50
    pub limit: Option<u64>,
    /// default: 0
    pub offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotificationUnreadCount {
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShareAccessRequest {
    pub linkkeys_domain: String,
    pub linkkeys_user_id: String,
    pub resource_type: ResourceType,
    pub resource_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResourceRef {
    pub resource_type: ResourceType,
    pub resource_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberRoleRef {
    pub member_id: MemberID,
    pub role_id: RoleID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberSkillRef {
    pub member_id: MemberID,
    pub skill_id: SkillID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupSkillRef {
    pub group_id: GroupID,
    pub skill_id: SkillID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupMemberRef {
    pub group_id: GroupID,
    pub member_id: MemberID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectTaskRef {
    pub project_id: ProjectID,
    pub task_id: TaskID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectTaskOrderRequest {
    pub project_id: ProjectID,
    pub task_id: TaskID,
    pub position: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectMemberRef {
    pub project_id: ProjectID,
    pub member_id: MemberID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectOwnerRef {
    pub project_id: ProjectID,
    pub member_id: MemberID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DependencyRef {
    pub dependent_type: DependencyNodeType,
    pub dependent_id: String,
    pub dependency_type: DependencyNodeType,
    pub dependency_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DependencyTarget {
    pub r#type: DependencyNodeType,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DependencyNode {
    pub r#type: DependencyNodeType,
    pub id: String,
    pub title: String,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DependencyGraph {
    pub dependencies: Vec<DependencyNode>,
    pub dependents: Vec<DependencyNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grant {
    pub grantee_type: GranteeType,
    pub grantee_id: String,
    pub access_level: AccessLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskGrantRef {
    pub task_id: TaskID,
    pub grantee_type: GranteeType,
    pub grantee_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PutTaskGrantRequest {
    pub task_id: TaskID,
    pub grantee_type: GranteeType,
    pub grantee_id: String,
    pub access_level: AccessLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetTaskVisibilityRequest {
    pub task_id: TaskID,
    pub visibility: AccessLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectGrantRef {
    pub project_id: ProjectID,
    pub grantee_type: GranteeType,
    pub grantee_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PutProjectGrantRequest {
    pub project_id: ProjectID,
    pub grantee_type: GranteeType,
    pub grantee_id: String,
    pub access_level: AccessLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetProjectVisibilityRequest {
    pub project_id: ProjectID,
    pub visibility: AccessLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveSettings {
    /// default: false
    pub bug_reports_enabled: Option<bool>,
    pub bug_reports_project_id: Option<ProjectID>,
    /// default: "read"
    pub default_project_visibility: Option<AccessLevel>,
    /// default: 720
    pub session_lifetime_hours: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateSettingsRequest {
    pub house_id: HouseID,
    pub settings: EffectiveSettings,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BugReportRequest {
    pub house_id: HouseID,
    /// constraint: size in 1..=512
    pub title: String,
    pub description: Option<String>,
}

impl BugReportRequest {
    /// Validate this value against the constraints declared in the CSIL spec.
    pub fn validate(&self) -> Result<(), ValidationError> {
        {
            let v = &self.title;
            if v.is_empty() || v.len() > 512usize {
                return Err(ValidationError {
                    field: "title".to_string(),
                    message: "length must be in 1..=512".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServiceError {
    pub code: u64,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActAsScopeSetRequest {
    pub grantee_domain: Option<String>,
    pub grantee_user_id: Option<String>,
    pub grantee_application_id: Option<String>,
    pub local_rp_fingerprint: Option<String>,
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActAsScopeSetResponse {
    pub signed_scope_set: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExchangeActAsCredentialRequest {
    pub credential: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActAsTokenResponse {
    pub token: String,
    pub domain: String,
    pub user_id: String,
    pub expires_at: time::OffsetDateTime,
    pub grant_id: String,
    pub grantee: String,
    pub scopes: Vec<String>,
}

pub type CalendarMigrationRowItems = Vec<CalendarMigrationRow>;

pub type CalendarTrashEntryItems = Vec<CalendarTrashEntry>;

pub type CommentItems = Vec<Comment>;

pub type EventItems = Vec<Event>;

pub type GrantItems = Vec<Grant>;

pub type GroupItems = Vec<Group>;

pub type HouseItems = Vec<House>;

pub type MemberItems = Vec<Member>;

pub type MemberAuditItems = Vec<MemberAudit>;

pub type MilestoneItems = Vec<Milestone>;

pub type NotificationItems = Vec<Notification>;

pub type RoleItems = Vec<Role>;

pub type ShareItems = Vec<Share>;

pub type SkillItems = Vec<Skill>;

pub type TrustedDomainItems = Vec<TrustedDomain>;

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarSubscription {
    pub subject_member_id: MemberID,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarView {
    pub house_id: HouseID,
    pub viewer_member_id: MemberID,
    pub subscriptions: Option<Vec<CalendarSubscription>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventDecision {
    pub event_id: EventID,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarStatus {
    pub house_id: HouseID,
    pub available: bool,
    pub enabled: bool,
    pub ready: bool,
    pub connected: bool,
    pub last_error: Option<String>,
    pub sync_pending_since: Option<time::OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigureCalendarRequest {
    pub house_id: HouseID,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarConnectResponse {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompleteCalendarConnectRequest {
    pub house_id: HouseID,
    pub grant_id: String,
    pub nonce: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarTrashEntry {
    pub trash_id: String,
    pub event: Event,
    pub deleted_at: time::OffsetDateTime,
    pub expires_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestoreCalendarEventRequest {
    pub house_id: HouseID,
    pub trash_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarMigrationRow {
    pub event_id: EventID,
    pub title: String,
    pub disposition: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDeadlineRequest {
    pub project_id: ProjectID,
    pub range_start: time::OffsetDateTime,
    pub range_end: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDeadline {
    pub task_id: TaskID,
    pub title: String,
    pub due_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDeadlineList {
    pub enabled: bool,
    pub pending: bool,
    pub category: String,
    pub last_error: Option<String>,
    pub deadlines: Vec<ProjectDeadline>,
}

pub type AuditID = String;

#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub audit_id: AuditID,
    pub house_id: Option<HouseID>,
    pub actor_member_id: Option<MemberID>,
    pub actor_domain: String,
    pub actor_user_id: String,
    pub service_name: String,
    pub method: String,
    pub action: String,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    pub outcome: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub detail: Option<String>,
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditQuery {
    pub house_id: HouseID,
    pub actor_member_id: Option<MemberID>,
    pub resource_type: Option<String>,
    pub action: Option<String>,
    pub since: Option<time::OffsetDateTime>,
    pub until: Option<time::OffsetDateTime>,
    pub cursor: Option<String>,
    /// default: 100
    pub limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditPage {
    pub entries: Vec<AuditEntry>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrashItem {
    pub resource_type: String,
    pub resource_id: String,
    pub house_id: HouseID,
    pub title: Option<String>,
    pub deleted_at: time::OffsetDateTime,
    pub deleted_by_member_id: Option<MemberID>,
    pub deleted_op_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrashPage {
    pub items: Vec<TrashItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestoreRequest {
    pub house_id: HouseID,
    pub deleted_op_id: Option<String>,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PurgeRequest {
    pub house_id: HouseID,
    pub resource_type: String,
    pub resource_id: String,
}
