//! `audit_log`: logins, role and sharing changes, admin actions. Never secrets.

use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

/// Actions written to the audit log; the strings are stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    LoginSucceeded,
    LoginFailed,
    LoginPaused,
    Logout,
    PasswordChanged,
    PasswordChangeFailed,
    SessionRevoked,
    /// A user signed out all their other devices (detail: how many sessions ended).
    OtherSessionsRevoked,
    /// A user made a key for another program (target: the key; detail: its kind, the vehicle's ID and the days it
    /// is valid; never its name or the key itself).
    AccessKeyCreated,
    /// A user made a key valid anew.
    AccessKeyRenewed,
    /// A user revoked a key.
    AccessKeyRevoked,
    /// A session ended by the server (detail says why).
    SessionEnded,
    /// A login or password check refused by the rate limit (at most one entry
    /// per client network and minute).
    AuthRateLimited,
    /// An attempt refused because of a pause (at most one entry per key and
    /// network and minute).
    AuthRefusedPaused,
    /// First run: the `admin` user was created (detail: where the password came from).
    FirstRunAdminCreated,
    /// A start replaced the unused generated first-run password.
    FirstRunPasswordReplaced,
    /// An admin changed the instance settings (detail: the new values).
    InstanceSettingsChanged,
    /// The first-run setup wizard was finished.
    SetupCompleted,
    /// A user picked another username (detail: old and new name).
    UsernameChanged,
    /// A user changed their display name (detail: old and new name).
    DisplayNameChanged,
    /// A password was reset to a one-time password that must be changed at
    /// the next sign-in: by an admin (detail `via: admin`) or an operator with
    /// `gefuel admin reset-password` (`via: cli`).
    PasswordReset,
    /// A wrong password typed for a step-up or to switch TOTP off.
    PasswordCheckFailed,
    /// The password was typed again (step-up).
    Reauthenticated,
    /// The password was right; the login waits for the TOTP code.
    LoginTotpRequired,
    /// A wrong, replayed or malformed TOTP or recovery code.
    TotpFailed,
    /// A user confirmed a new authenticator (TOTP is on).
    TotpEnabled,
    /// A user switched TOTP off (with password and code).
    TotpDisabled,
    /// An admin (detail `via: admin`) or an operator (`via: cli`) removed a
    /// user's TOTP.
    TotpReset,
    /// The 100th wrong code since the last accepted one: TOTP codes are
    /// refused until a recovery code or a reset.
    TotpLocked,
    /// A user replaced their recovery codes with new ones.
    TotpRecoveryCodesRenewed,
    /// A sign-in through the identity provider that did not end in a session
    /// (detail: the reason, never tokens or codes).
    OidcLoginFailed,
    /// A user linked an identity of the provider to their account.
    OidcLinked,
    /// A user removed a linked identity.
    OidcUnlinked,
    /// The password-login mode changed (detail: the new mode, `via` admin or cli).
    PasswordLoginChanged,
    /// A user who is no admin typed the right password while password login
    /// is limited to admins (break-glass); written at most once a minute per
    /// user.
    PasswordLoginRefused,
    /// A user created an invitation (detail: when it expires, or the vehicle's ID
    /// and the role; never the token).
    InvitationCreated,
    /// An invitation was revoked (by its creator or an admin).
    InvitationRevoked,
    /// Someone accepted an invitation (actor: that user; detail: the inviter,
    /// and `via`: `password` or `oidc` for a new account, `signed_in` for a
    /// vehicle, then also with its ID and the role).
    InvitationAccepted,
    /// A token that leads to no open invitation (wrong, used, revoked,
    /// expired); at most one entry per client network and minute.
    InvitationRefused,
    /// The identity provider vouched for someone who got an account at their
    /// first sign-in (`OIDC_SIGNUP=open`).
    UserSignedUp,
    /// An admin disabled an account (detail: how many sessions ended).
    UserDisabled,
    /// An admin enabled an account again.
    UserEnabled,
    /// An admin made a user an instance admin.
    AdminGranted,
    /// An admin took the instance admin role away.
    AdminRevoked,
    /// A user created a vehicle (target: the vehicle). Vehicle entries never hold the
    /// vehicle's contents (name, plates, …): admins read the audit log and must
    /// not see them.
    VehicleCreated,
    /// The owner changed a vehicle or its plates (detail: the names of the
    /// changed fields, never their values).
    VehicleUpdated,
    /// The owner deleted a vehicle (soft; detail: how many open invitations to it
    /// ended).
    VehicleDeleted,
    /// The owner archived a vehicle (detail: the names of what they typed, never the values).
    VehicleArchived,
    /// The owner took a vehicle back into use.
    VehicleReactivated,
    /// The owner shared the vehicle with an account from the list (target: the
    /// vehicle; detail: the account's ID and the role).
    VehicleMemberAdded,
    /// The owner changed a member's role (target: the vehicle; detail: the
    /// member's ID, the old and the new role).
    VehicleMemberRoleChanged,
    /// The owner removed a member (detail: the member's ID and role).
    VehicleMemberRemoved,
    /// A member left the vehicle (detail: the role they had).
    VehicleLeft,
    /// The owner handed the vehicle to a member (detail: the new owner's ID, the
    /// role the old owner keeps, how many open invitations ended).
    VehicleTransferred,
    /// A user logged a fuel stop (target: the stop; detail: the vehicle's ID).
    /// Like vehicle entries, fuel stop entries never hold contents.
    FuelStopCreated,
    /// A user changed a fuel stop (detail: the vehicle's ID and the names of the
    /// changed fields, never their values).
    FuelStopUpdated,
    /// A user deleted a fuel stop (soft; detail: the vehicle's ID).
    FuelStopDeleted,
    /// A user brought a deleted fuel stop back (detail: the vehicle's ID).
    FuelStopRestored,
    /// A user logged a cost (target: the cost; detail: the vehicle's ID). Never contents, also not
    /// its category.
    CostCreated,
    /// A user changed a cost (detail: the vehicle's ID and the names of the changed fields, never
    /// their values).
    CostUpdated,
    /// A user deleted a cost (soft; detail: the vehicle's ID).
    CostDeleted,
    /// A user brought a deleted cost back (detail: the vehicle's ID).
    CostRestored,
    /// A user made a plan (target: the plan; detail: the vehicle's ID). Never contents, also not its kind.
    PlanCreated,
    /// A user changed a plan (detail: the vehicle's ID and the names of the changed fields, never their
    /// values), or the app renewed or ended a contract (then without an actor).
    PlanUpdated,
    /// A user deleted a plan (soft; detail: the vehicle's ID).
    PlanDeleted,
    /// A user brought a deleted plan back (detail: the vehicle's ID).
    PlanRestored,
    /// A user completed a plan with a cost (target: the plan; detail: the IDs of the vehicle and the cost).
    PlanDone,
    /// Push messages were switched on for a browser (detail: nothing of its address).
    PushDeviceAdded,
    /// A user removed a device from their push messages.
    PushDeviceRemoved,
    /// A user set up reminders by mail, Telegram or Discord (target: the channel; nothing about where it leads).
    ChannelAdded,
    /// The code for a channel came back, or a Discord webhook worked.
    ChannelConfirmed,
    /// A user removed a channel; without an actor: by the link in a mail.
    ChannelRemoved,
    /// A user stored an import (target: the import; detail: per vehicle its ID and how many stops).
    /// There is no entry per stop.
    ImportStored,
    /// Someone undid an import (detail: per vehicle its ID, how many stops went and how many got the
    /// mark "a stop before this one is missing").
    ImportUndone,
    /// The job deleted vehicles, fuel stops, costs and plans for good, 30 days after they were
    /// deleted (no actor, no target; detail: how many of each, nothing else).
    DeletedDataPurged,
    /// A user downloaded the CSV of a vehicle (target: the vehicle; no contents).
    VehicleExported,
    /// A user downloaded their JSON backup (detail: how many vehicles).
    BackupExported,
    /// An admin had the map of a country fetched (detail: its code) ...
    MapDownloadStarted,
    /// ... or deleted.
    MapRemoved,
}

impl Action {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LoginSucceeded => "login_succeeded",
            Self::LoginFailed => "login_failed",
            Self::LoginPaused => "login_paused",
            Self::Logout => "logout",
            Self::PasswordChanged => "password_changed",
            Self::PasswordChangeFailed => "password_change_failed",
            Self::SessionRevoked => "session_revoked",
            Self::OtherSessionsRevoked => "other_sessions_revoked",
            Self::AccessKeyCreated => "access_key_created",
            Self::AccessKeyRenewed => "access_key_renewed",
            Self::AccessKeyRevoked => "access_key_revoked",
            Self::SessionEnded => "session_ended",
            Self::AuthRateLimited => "auth_rate_limited",
            Self::AuthRefusedPaused => "auth_refused_paused",
            Self::FirstRunAdminCreated => "first_run_admin_created",
            Self::FirstRunPasswordReplaced => "first_run_password_replaced",
            Self::InstanceSettingsChanged => "instance_settings_changed",
            Self::SetupCompleted => "setup_completed",
            Self::UsernameChanged => "username_changed",
            Self::DisplayNameChanged => "display_name_changed",
            Self::PasswordReset => "password_reset",
            Self::PasswordCheckFailed => "password_check_failed",
            Self::Reauthenticated => "reauthenticated",
            Self::LoginTotpRequired => "login_totp_required",
            Self::TotpFailed => "totp_failed",
            Self::TotpEnabled => "totp_enabled",
            Self::TotpDisabled => "totp_disabled",
            Self::TotpReset => "totp_reset",
            Self::TotpLocked => "totp_locked",
            Self::TotpRecoveryCodesRenewed => "totp_recovery_codes_renewed",
            Self::OidcLoginFailed => "oidc_login_failed",
            Self::OidcLinked => "oidc_linked",
            Self::OidcUnlinked => "oidc_unlinked",
            Self::PasswordLoginChanged => "password_login_changed",
            Self::PasswordLoginRefused => "password_login_refused",
            Self::InvitationCreated => "invitation_created",
            Self::InvitationRevoked => "invitation_revoked",
            Self::InvitationAccepted => "invitation_accepted",
            Self::InvitationRefused => "invitation_refused",
            Self::UserSignedUp => "user_signed_up",
            Self::UserDisabled => "user_disabled",
            Self::UserEnabled => "user_enabled",
            Self::AdminGranted => "admin_granted",
            Self::AdminRevoked => "admin_revoked",
            Self::VehicleCreated => "vehicle_created",
            Self::VehicleUpdated => "vehicle_updated",
            Self::VehicleDeleted => "vehicle_deleted",
            Self::VehicleArchived => "vehicle_archived",
            Self::VehicleReactivated => "vehicle_reactivated",
            Self::VehicleMemberAdded => "vehicle_member_added",
            Self::VehicleMemberRoleChanged => "vehicle_member_role_changed",
            Self::VehicleMemberRemoved => "vehicle_member_removed",
            Self::VehicleLeft => "vehicle_left",
            Self::VehicleTransferred => "vehicle_transferred",
            Self::FuelStopCreated => "fuel_stop_created",
            Self::FuelStopUpdated => "fuel_stop_updated",
            Self::FuelStopDeleted => "fuel_stop_deleted",
            Self::FuelStopRestored => "fuel_stop_restored",
            Self::CostCreated => "cost_created",
            Self::CostUpdated => "cost_updated",
            Self::CostDeleted => "cost_deleted",
            Self::CostRestored => "cost_restored",
            Self::PlanCreated => "plan_created",
            Self::PlanUpdated => "plan_updated",
            Self::PlanDeleted => "plan_deleted",
            Self::PlanRestored => "plan_restored",
            Self::PlanDone => "plan_done",
            Self::PushDeviceAdded => "push_device_added",
            Self::PushDeviceRemoved => "push_device_removed",
            Self::ChannelAdded => "channel_added",
            Self::ChannelConfirmed => "channel_confirmed",
            Self::ChannelRemoved => "channel_removed",
            Self::ImportStored => "import_stored",
            Self::ImportUndone => "import_undone",
            Self::DeletedDataPurged => "deleted_data_purged",
            Self::VehicleExported => "vehicle_exported",
            Self::BackupExported => "backup_exported",
            Self::MapDownloadStarted => "map_download_started",
            Self::MapRemoved => "map_removed",
        }
    }
}

/// One entry. `detail` must be a JSON object without secrets (no passwords,
/// tokens, or typed usernames).
pub async fn record(
    executor: impl PgExecutor<'_>,
    actor: Option<Uuid>,
    action: Action,
    target: Option<(&str, Uuid)>,
    detail: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO audit_log (actor_user_id, action, target_type, target_id, detail)
         VALUES ($1, $2, $3, $4, $5)",
        actor,
        action.as_str(),
        target.map(|(kind, _)| kind),
        target.map(|(_, id)| id),
        detail,
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: Uuid,
    pub at: time::OffsetDateTime,
    pub actor_user_id: Option<Uuid>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub detail: Value,
}

/// Entries older than `before` (an entry ID; IDs are time-ordered `UUIDv7`),
/// newest first.
pub async fn page(
    pool: &sqlx::PgPool,
    before: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Entry>, sqlx::Error> {
    sqlx::query_as!(
        Entry,
        "SELECT id, at, actor_user_id, action, target_type, target_id, detail
         FROM audit_log
         WHERE $1::uuid IS NULL OR id < $1
         ORDER BY id DESC
         LIMIT $2",
        before,
        limit,
    )
    .fetch_all(pool)
    .await
}
