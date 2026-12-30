//! Sharing a vehicle: `/vehicles/{vehicle_id}/member-candidates`, `/members`,
//! `/invitations`, `/leave` and `/transfer`. Accepting an invitation is in
//! `invitations`.
//!
//! - Two ways to share, each switched on or off by an instance admin: from the
//!   list of accounts (a member at once) and with a link. Both are only for
//!   people who have an account. While the list is off, nothing here tells which
//!   accounts exist.
//! - Everyone with access sees the members; the rest is for the owner ([`Own`]),
//!   but for leaving. An instance admin sees nothing of it.
//! - While the vehicle is archived nobody gets access or a higher role; taking access away and leaving
//!   go on.
//! - Adding someone, a new invitation and a transfer need the step-up: they give
//!   someone a lasting right that a borrowed unlocked phone must not give away.
//! - Audit entries hold IDs and roles only.
//! - Whoever a change happened to finds it in the inbox (`db::inbox`), written in the same transaction; one's own
//!   actions are not told.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::{
        CurrentUser,
        vehicle::{MemberRole, Own, OwnAlways, Read, VEHICLE_ARCHIVED, VehicleAccess, VehicleRole},
    },
    api::{
        extract::{ApiJson, ApiPath},
        invitations::{DISPLAY_NAME_MAX, MAX_OPEN_PER_USER, parse_note},
        vehicles::VehicleResponse,
    },
    auth::session::Token,
    db::{self, audit::Action, inbox::SharingNews, members::Member},
    error::{ApiError, ProblemDoc},
    text,
    web::AppState,
};

/// What the old owner may do after a transfer; the new owner can change it.
const ROLE_AFTER_TRANSFER: MemberRole = MemberRole::Member;

fn stored_role(stored: &str) -> Result<MemberRole, ApiError> {
    MemberRole::parse(stored)
        .ok_or_else(|| ApiError::Internal(format!("unknown member role {stored}").into()))
}

const LIST_OFF: ApiError = ApiError::SharingOff("sharing_from_list_off");
const LINK_OFF: ApiError = ApiError::SharingOff("sharing_by_link_off");

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateVehicleInvitation {
    pub role: MemberRole,
    /// Who it is for (1 to 100 characters, no control characters), so the
    /// list can be told apart. Only the owner sees it.
    #[serde(default)]
    pub note: Option<String>,
}

/// A new invitation to a vehicle. The link is shown this once: only a hash of
/// its token is kept.
#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedVehicleInvitation {
    pub id: Uuid,
    /// `PUBLIC_URL` + `/invite#` + the token. Share it with the person.
    pub link: String,
    pub role: MemberRole,
    pub note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// An open invitation to a vehicle.
#[derive(Debug, Serialize, ToSchema)]
pub struct VehicleInvitationInfo {
    pub id: Uuid,
    pub role: MemberRole,
    pub note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// Invites someone to the vehicle (owner only) and returns the link, once.
/// Needs the step-up. Valid for 7 days, single use; ends when the vehicle is
/// deleted or changes owner. At most 20 open invitations per user, those to
/// the instance included. Only for people who have an account
/// (`POST /invitations/join`). An admin can switch links off
/// (`403 sharing_by_link_off`; open ones end then).
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/invitations",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = CreateVehicleInvitation,
    responses(
        (status = 201, description = "Created; `link` is shown only now", body = CreatedVehicleInvitation),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner shares the vehicle; `sharing_by_link_off`; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_open_invitations`: revoke one first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`note`: `too_long`, `invalid`; `body`: `invalid` (also another role than `member` or `read_only`)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn invite_to_vehicle(
    State(state): State<AppState>,
    user: CurrentUser,
    access: VehicleAccess<Own>,
    ApiJson(body): ApiJson<CreateVehicleInvitation>,
) -> Result<(StatusCode, Json<CreatedVehicleInvitation>), ApiError> {
    if !db::instance::sharing(&state.pool).await?.by_link {
        return Err(LINK_OFF);
    }
    let note = parse_note(body.note.as_deref())?;
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let token = Token::generate();
    let mut tx = state.pool.begin().await?;
    // Again under a lock: switching links off ends every link made before it.
    if !db::instance::sharing_for_share(&mut *tx).await?.by_link {
        return Err(LINK_OFF);
    }
    access.lock(&mut *tx).await?;
    // One at a time per user, so the limit holds under concurrent requests; an
    // account disabled meanwhile must not leave a new invitation behind.
    let inviter = db::users::target_for_update(&mut *tx, access.user_id()).await?;
    if inviter.is_none_or(|inviter| inviter.disabled) {
        return Err(ApiError::Unauthorized);
    }
    if db::invitations::open_count_of(&mut *tx, access.user_id()).await? >= MAX_OPEN_PER_USER {
        return Err(ApiError::Conflict("too_many_open_invitations"));
    }
    let created = db::invitations::create_for_vehicle(
        &mut *tx,
        &access,
        &token.hash(),
        body.role,
        note.as_deref(),
    )
    .await?;
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::InvitationCreated,
        Some(("invitation", created.id)),
        json!({ "vehicle_id": access.vehicle_id(), "role": body.role }),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedVehicleInvitation {
            id: created.id,
            link: format!("{}/invite#{}", state.config.public_url, token.expose()),
            role: body.role,
            note,
            expires_at: created.expires_at,
        }),
    ))
}

/// The open invitations to the vehicle, newest first (owner only). The links
/// are not shown again.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/invitations",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "Open invitations", body = Vec<VehicleInvitationInfo>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only for the owner", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn vehicle_invitations(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
) -> Result<Json<Vec<VehicleInvitationInfo>>, ApiError> {
    db::invitations::list_open_of_vehicle(&state.pool, &access)
        .await?
        .into_iter()
        .map(|open| {
            Ok(VehicleInvitationInfo {
                id: open.id,
                role: stored_role(&open.role)?,
                note: open.note,
                created_at: open.created_at,
                expires_at: open.expires_at,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()
        .map(Json)
}

/// Revokes an open invitation to the vehicle (owner only). One that is used,
/// revoked or expired, or belongs to another vehicle, gives 404.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/invitations/{invitation_id}",
    tag = "vehicles",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("invitation_id" = Uuid, Path, description = "Invitation ID from the list"),
    ),
    responses(
        (status = 204, description = "Revoked: the link no longer works"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only for the owner", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn revoke_vehicle_invitation(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
    ApiPath((_, invitation_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    if !db::invitations::revoke_of_vehicle(&mut *tx, &access, invitation_id).await? {
        return Err(ApiError::NotFound);
    }
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::InvitationRevoked,
        Some(("invitation", invitation_id)),
        json!({ "created_by": access.user_id(), "vehicle_id": access.vehicle_id() }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Someone the vehicle is shared with.
#[derive(Debug, Serialize, ToSchema)]
pub struct MemberInfo {
    pub user_id: Uuid,
    pub display_name: String,
    pub role: MemberRole,
}

impl TryFrom<Member> for MemberInfo {
    type Error = ApiError;

    fn try_from(member: Member) -> Result<Self, ApiError> {
        Ok(Self {
            user_id: member.user_id,
            display_name: member.display_name,
            role: stored_role(&member.role)?,
        })
    }
}

/// The people the vehicle is shared with, by display name, for everyone who has
/// access. The owner is not in the list (see `owner_display_name` of the
/// vehicle).
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/members",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The members", body = Vec<MemberInfo>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn members(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Json<Vec<MemberInfo>>, ApiError> {
    db::members::list(&state.pool, &access)
        .await?
        .into_iter()
        .map(MemberInfo::try_from)
        .collect::<Result<Vec<_>, ApiError>>()
        .map(Json)
}

/// Most accounts one search returns.
const MAX_CANDIDATES: usize = 50;
/// Longest search text, in characters: that of a display name.
const SEARCH_MAX: usize = DISPLAY_NAME_MAX;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct CandidateQuery {
    /// Part of the display name, up to 100 characters; case and accents do not
    /// matter. Left out or empty: everyone.
    #[serde(default)]
    pub search: Option<String>,
}

/// An account the vehicle can be shared with.
#[derive(Debug, Serialize, ToSchema)]
pub struct MemberCandidate {
    pub user_id: Uuid,
    pub display_name: String,
    /// Only when another account has the same display name, to tell them
    /// apart; else `null`.
    pub username: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MemberCandidates {
    /// By display name, at most 50.
    pub users: Vec<MemberCandidate>,
    /// There are more: search for a longer part of the name.
    pub more: bool,
}

/// The accounts the vehicle can be shared with (owner only): enabled ones
/// without access to it. Only while an admin allows sharing from the list, else
/// `403 sharing_from_list_off`. At most 60 searches per minute and user.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/member-candidates",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), CandidateQuery),
    responses(
        (status = 200, description = "The accounts found", body = MemberCandidates),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only for the owner; `sharing_from_list_off`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`search`: `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn member_candidates(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
    query: Result<Query<CandidateQuery>, QueryRejection>,
) -> Result<Json<MemberCandidates>, ApiError> {
    state.auth.limiters.check_search(access.user_id())?;
    if !db::instance::sharing(&state.pool).await?.from_list {
        return Err(LIST_OFF);
    }
    let Query(query) = query.map_err(|_| ApiError::field("search", "invalid"))?;
    let search = query.search.as_deref().unwrap_or("").trim();
    if search.chars().count() > SEARCH_MAX {
        return Err(ApiError::field("search", "too_long"));
    }
    if text::has_hidden(search) {
        return Err(ApiError::field("search", "invalid"));
    }
    let limit = i64::try_from(MAX_CANDIDATES + 1).unwrap_or(i64::MAX);
    let mut found = db::members::candidates(&state.pool, &access, search, limit).await?;
    let more = found.len() > MAX_CANDIDATES;
    found.truncate(MAX_CANDIDATES);
    Ok(Json(MemberCandidates {
        users: found
            .into_iter()
            .map(|user| MemberCandidate {
                user_id: user.id,
                display_name: user.display_name,
                username: user.username,
            })
            .collect(),
        more,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddMember {
    /// From `GET /vehicles/{vehicle_id}/member-candidates`.
    pub user_id: Uuid,
    pub role: MemberRole,
}

/// Shares the vehicle with an account from the list (owner only): that person
/// is a member at once, without accepting, and can leave at any time. Needs the
/// step-up. Only while an admin allows sharing from the list, else
/// `403 sharing_from_list_off`.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/members",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = AddMember,
    responses(
        (status = 201, description = "The new member", body = MemberInfo),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only for the owner; `sharing_from_list_off`; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`own_vehicle`: that is the owner; `already_member`: the role stays, change it with `PUT`; `too_many_members`: the vehicle is shared with 50 people", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`user_id`: `unknown` (no such account, or a disabled one: the same answer); `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn add_member(
    State(state): State<AppState>,
    user: CurrentUser,
    access: VehicleAccess<Own>,
    ApiJson(body): ApiJson<AddMember>,
) -> Result<(StatusCode, Json<MemberInfo>), ApiError> {
    if !db::instance::sharing(&state.pool).await?.from_list {
        return Err(LIST_OFF);
    }
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let mut tx = state.pool.begin().await?;
    // Again under the locks (settings, vehicle, users): nobody is added after
    // the list was switched off, and never twice.
    if !db::instance::sharing_for_share(&mut *tx).await?.from_list {
        return Err(LIST_OFF);
    }
    access.lock(&mut *tx).await?;
    let enabled = db::users::lock_enabled(&mut tx, &[access.user_id(), body.user_id]).await?;
    if !enabled.contains(&access.user_id()) {
        return Err(ApiError::Unauthorized);
    }
    match db::vehicles::role(&mut *tx, access.vehicle_id(), body.user_id).await? {
        Some(VehicleRole::Owner) => return Err(ApiError::Conflict("own_vehicle")),
        Some(_) => return Err(ApiError::Conflict("already_member")),
        None => {}
    }
    if !enabled.contains(&body.user_id) {
        return Err(ApiError::field("user_id", "unknown"));
    }
    if !db::limits::member_fits(&mut *tx, access.vehicle_id()).await? {
        return Err(ApiError::Conflict("too_many_members"));
    }
    db::members::add(
        &mut *tx,
        access.vehicle_id(),
        body.user_id,
        body.role,
        access.user_id(),
    )
    .await?;
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::VehicleMemberAdded,
        Some(("vehicle", access.vehicle_id())),
        json!({ "user_id": body.user_id, "role": body.role }),
    )
    .await?;
    let news = SharingNews {
        user_id: body.user_id,
        kind: "access_granted",
        vehicle_id: access.vehicle_id(),
        actor_id: access.user_id(),
        role: Some(body.role.as_str()),
    };
    db::inbox::tell_sharing(&mut tx, news).await?;
    let member = db::members::get(&mut *tx, &access, body.user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let member = MemberInfo::try_from(member)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(member)))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetMemberRole {
    pub role: MemberRole,
}

/// Changes a member's role (owner only), from their next request on. The same
/// role again changes nothing. Ownership moves only with
/// `POST /vehicles/{vehicle_id}/transfer`. While the vehicle is archived only to a lower role.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/members/{user_id}",
    tag = "vehicles",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("user_id" = Uuid, Path, description = "The member's user ID, from the list"),
    ),
    request_body = SetMemberRole,
    responses(
        (status = 200, description = "The member as they are now", body = MemberInfo),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only for the owner", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, or this user is no member of it (the owner is none)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`vehicle_archived`: a higher role in the archive", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`body`: `invalid` (also another role than `member` or `read_only`)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn set_member_role(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
    ApiPath((_, user_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<SetMemberRole>,
) -> Result<Json<MemberInfo>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let archived = access.lock(&mut *tx).await?;
    let member = db::members::get(&mut *tx, &access, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let mut member = MemberInfo::try_from(member)?;
    if member.role != body.role {
        if archived && VehicleRole::from(body.role) > member.role.into() {
            return Err(VEHICLE_ARCHIVED);
        }
        db::members::set_role(&mut *tx, &access, user_id, body.role).await?;
        db::audit::record(
            &mut *tx,
            Some(access.user_id()),
            Action::VehicleMemberRoleChanged,
            Some(("vehicle", access.vehicle_id())),
            json!({ "user_id": user_id, "from": member.role, "to": body.role }),
        )
        .await?;
        let news = SharingNews {
            user_id,
            kind: "access_changed",
            vehicle_id: access.vehicle_id(),
            actor_id: access.user_id(),
            role: Some(body.role.as_str()),
        };
        db::inbox::tell_sharing(&mut tx, news).await?;
        member.role = body.role;
    }
    tx.commit().await?;
    Ok(Json(member))
}

/// Takes a member's access away (owner only), at once. The stops they logged
/// stay. They come back only when the owner shares it again.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/members/{user_id}",
    tag = "vehicles",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("user_id" = Uuid, Path, description = "The member's user ID, from the list"),
    ),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only for the owner (to give up one's own access: `POST /vehicles/{vehicle_id}/leave`)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, or this user is no member of it (the owner is none)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove_member(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
    ApiPath((_, user_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    let role = db::members::remove(&mut *tx, &access, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::VehicleMemberRemoved,
        Some(("vehicle", access.vehicle_id())),
        json!({ "user_id": user_id, "role": role }),
    )
    .await?;
    db::inbox::access_ended(&mut tx, access.vehicle_id(), &[user_id], true).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Gives up one's own access to a shared vehicle. The owner cannot leave
/// (`409 owner_cannot_leave`): transfer or delete the vehicle.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/leave",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 204, description = "Left; only the owner can share it again"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`owner_cannot_leave`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn leave(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    if !db::members::lock_vehicle(&mut *tx, &access).await? {
        return Err(ApiError::NotFound);
    }
    let Some(role) = db::members::leave(&mut *tx, &access).await? else {
        let role = db::vehicles::role(&mut *tx, access.vehicle_id(), access.user_id()).await?;
        return Err(match role {
            Some(VehicleRole::Owner) => ApiError::Conflict("owner_cannot_leave"),
            // Removed meanwhile.
            _ => ApiError::NotFound,
        });
    };
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::VehicleLeft,
        Some(("vehicle", access.vehicle_id())),
        json!({ "role": role }),
    )
    .await?;
    let (vehicle_id, user_id) = (access.vehicle_id(), access.user_id());
    db::inbox::access_ended(&mut tx, vehicle_id, &[user_id], false).await?;
    if let Some(owner) = db::vehicles::owner(&mut *tx, &access).await? {
        let news = SharingNews {
            user_id: owner,
            kind: "member_left",
            vehicle_id,
            actor_id: user_id,
            role: None,
        };
        db::inbox::tell_sharing(&mut tx, news).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferVehicle {
    /// The member who becomes the owner.
    pub user_id: Uuid,
}

/// Hands the vehicle to one of its members (owner only). Needs the step-up:
/// only the new owner can give it back. The old owner stays as a member
/// (the new owner can change that, the old one can leave), open invitations to
/// the vehicle end, and everyone's default vehicle stays.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/transfer",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = TransferVehicle,
    responses(
        (status = 200, description = "The vehicle as the old owner sees it now", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`user_disabled`: the member's account is disabled; `recipient_has_too_many_vehicles`: they own 100 already", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`user_id`: `not_a_member`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn transfer(
    State(state): State<AppState>,
    user: CurrentUser,
    access: VehicleAccess<Own>,
    ApiJson(body): ApiJson<TransferVehicle>,
) -> Result<Json<VehicleResponse>, ApiError> {
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    db::members::lock_people(&mut *tx, &access).await?;
    match db::members::is_disabled(&mut *tx, &access, body.user_id).await? {
        None => return Err(ApiError::field("user_id", "not_a_member")),
        Some(true) => return Err(ApiError::Conflict("user_disabled")),
        Some(false) => {}
    }
    if !db::limits::vehicles_fit(&mut tx, body.user_id, 1, true).await? {
        return Err(ApiError::Conflict("recipient_has_too_many_vehicles"));
    }
    db::members::transfer(&mut tx, &access, body.user_id, ROLE_AFTER_TRANSFER).await?;
    let revoked = db::vehicles::revoke_open_invitations(&mut *tx, &access).await?;
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::VehicleTransferred,
        Some(("vehicle", access.vehicle_id())),
        json!({
            "to": body.user_id,
            "old_owner_role": ROLE_AFTER_TRANSFER,
            "invitations_revoked": revoked,
        }),
    )
    .await?;
    let (vehicle_id, old_owner) = (access.vehicle_id(), access.user_id());
    db::inbox::forget_hidden_plans(&mut tx, vehicle_id, None).await?;
    db::inbox::forget_members(&mut *tx, vehicle_id, old_owner).await?;
    let news = SharingNews {
        user_id: body.user_id,
        kind: "ownership_received",
        vehicle_id,
        actor_id: old_owner,
        role: None,
    };
    db::inbox::tell_sharing(&mut tx, news).await?;
    let vehicle = db::vehicles::get(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::vehicles::plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(Json(VehicleResponse::new(vehicle, plates)?))
}
