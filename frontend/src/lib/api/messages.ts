/**
 * Texts for API failures. The server sends stable codes only; the words live in messages/.
 */
import { m } from '#lib/paraglide/messages.js';
import type { Failure } from './client.ts';

/** A sentence for a failure that is not about one field. */
export function failureMessage(failure: Failure): string {
	switch (failure.kind) {
		case 'retry':
			if (failure.code === 'oidc_unavailable') return m.error_oidc_unavailable();
			if (failure.code === 'channel_unreachable') return m.channel_unreachable();
			if (failure.status === 429) {
				return failure.seconds === null
					? m.error_too_many_requests()
					: m.error_too_many_requests_wait({ seconds: String(failure.seconds) });
			}
			return failure.seconds === null
				? m.error_unavailable()
				: m.error_busy_wait({ seconds: String(failure.seconds) });
		case 'network':
			return m.error_network();
		case 'unauthorized':
			if (failure.code === 'totp_attempts_used_up') return m.error_totp_attempts_used_up();
			if (failure.code === 'totp_reset') return m.error_totp_reset();
			return m.error_signed_out();
		case 'password_change_required':
			return m.error_password_change_required();
		case 'validation':
			return m.error_check_fields();
		case 'problem':
			if (failure.code === 'invalid_credentials') return m.error_invalid_credentials();
			if (failure.code === 'cross_site') return m.error_cross_site();
			if (failure.code === 'forbidden') return m.error_forbidden();
			if (failure.code === 'reauthentication_required') return m.error_reauthentication_required();
			if (failure.code === 'totp_already_enabled') return m.error_totp_already_enabled();
			if (failure.code === 'totp_not_enabled') return m.error_totp_not_enabled();
			if (failure.code === 'totp_not_started') return m.error_totp_not_started();
			if (failure.code === 'password_login_disabled') return m.error_password_login_disabled();
			if (failure.code === 'last_sign_in_method') return m.error_last_sign_in_method();
			if (failure.code === 'no_break_glass_admin') return m.error_no_break_glass_admin();
			if (failure.code === 'oidc_not_configured') return m.error_oidc_not_configured();
			if (failure.code === 'no_linked_identity') return m.error_no_linked_identity();
			if (failure.code === 'invitation_invalid') return m.error_invitation_invalid();
			if (failure.code === 'too_many_open_invitations') {
				return m.error_too_many_open_invitations();
			}
			if (failure.code === 'own_account') return m.error_own_account();
			if (failure.code === 'last_admin') return m.error_last_admin();
			if (failure.code === 'user_disabled') return m.error_user_disabled();
			if (failure.code === 'target_is_admin') return m.error_target_is_admin();
			if (failure.code === 'single_sign_on_only') return m.error_single_sign_on_only();
			if (failure.code === 'version_conflict') return m.error_version_conflict();
			if (failure.code === 'vehicle_archived') return m.error_vehicle_archived();
			if (failure.code === 'currency_locked') return m.error_currency_locked();
			if (failure.code === 'too_many_plates') return m.error_too_many_plates();
			if (failure.code === 'too_many_vehicles') return m.error_too_many_vehicles();
			if (failure.code === 'too_many_fuel_stops') return m.error_too_many_fuel_stops();
			if (failure.code === 'too_many_members') return m.error_too_many_members();
			if (failure.code === 'recipient_has_too_many_vehicles')
				return m.error_recipient_has_too_many_vehicles();
			if (failure.code === 'sharing_from_list_off') return m.error_sharing_from_list_off();
			if (failure.code === 'sharing_by_link_off') return m.error_sharing_by_link_off();
			if (failure.code === 'already_member') return m.error_already_member();
			if (failure.code === 'own_vehicle') return m.error_own_vehicle();
			if (failure.code === 'owner_cannot_leave') return m.error_owner_cannot_leave();
			if (failure.code === 'instance_invitation') return m.error_instance_invitation();
			if (failure.code === 'map_folder_missing') return m.map_folder_missing();
			if (failure.code === 'map_folder_read_only') return m.map_folder_read_only();
			if (failure.code === 'too_many_devices') return m.push_too_many();
			if (failure.code === 'push_off') return m.push_off();
			if (failure.code === 'channel_off') return m.channel_off();
			if (failure.code === 'channel_exists') return m.channel_exists();
			if (failure.code === 'code_expired') return m.channel_code_expired();
			if (failure.code === 'access_keys_off') return m.error_access_keys_off();
			if (failure.code === 'too_many_access_keys') return m.error_too_many_access_keys();
			if (failure.code === 'not_found') return m.error_not_found();
			return failure.requestId === null
				? m.error_unexpected()
				: m.error_unexpected_ref({ id: failure.requestId });
	}
}

/**
 * A sentence for `?oidc_error=<code>`, set by the server when the identity provider sent the
 * browser back without a sign-in (or a link).
 */
export function oidcErrorMessage(code: string): string {
	switch (code) {
		case 'denied':
			return m.oidc_error_denied();
		case 'not_linked':
			return m.oidc_error_not_linked();
		case 'already_linked':
			return m.oidc_error_already_linked();
		case 'unavailable':
			return m.error_oidc_unavailable();
		case 'signed_out':
			return m.oidc_error_signed_out();
		case 'invalid_state':
			return m.oidc_error_invalid_state();
		case 'other_identity':
			return m.oidc_error_other_identity();
		case 'invitation_invalid':
			return m.error_invitation_invalid();
		case 'username_taken':
			return m.field_username_taken();
		default:
			return m.oidc_error_failed();
	}
}

/** A hint next to an input for a rejected field. */
export function fieldMessage(field: string, code: string): string {
	switch (`${field}:${code}`) {
		case 'current_password:incorrect':
			return m.field_current_password_incorrect();
		case 'password:incorrect':
			return m.field_password_incorrect();
		case 'code:incorrect':
			return m.field_code_incorrect();
		case 'code:wrong':
		case 'code:invalid':
			return m.channel_code_wrong();
		case 'paid_total:not_allowed':
			return m.field_free_not_paid();
		case 'address:not_allowed':
		case 'address:invalid':
			return m.channel_address_invalid();
		case 'address:refused':
			return m.channel_address_refused();
		case 'webhook:not_allowed':
		case 'webhook:invalid':
		case 'webhook:unsupported':
			return m.channel_webhook_invalid();
		case 'webhook:gone':
		case 'webhook:refused':
			return m.channel_webhook_refused();
		case 'code:locked':
			return m.field_code_locked();
		case 'new_password:unchanged':
			return m.field_new_password_unchanged();
		case 'new_username:invalid':
			return m.field_username_invalid();
		case 'new_username:taken':
		case 'username:taken':
			return m.field_username_taken();
		case 'username:invalid':
			return m.field_username_invalid();
		case 'username:reserved':
			return m.field_username_reserved();
		case 'display_name:invalid':
		case 'note:invalid':
		case 'name:invalid':
		case 'plate:invalid':
		case 'fuel_type_other:invalid':
			return m.field_text_invalid();
		case 'currency:unknown_currency':
		case 'default_currency:unknown_currency':
			return m.field_currency_unknown();
		case 'currency:locked':
			return m.error_currency_locked();
		case 'fuel_type:required':
			return m.field_choose();
		case 'default_vehicle_id:unknown':
			return m.field_vehicle_unknown();
		case 'fuel_type_other:too_long':
			return m.field_fuel_too_long();
		case 'user_id:unknown':
			return m.field_user_unknown();
		case 'user_id:not_a_member':
			return m.field_user_not_a_member();
		case 'search:invalid':
			return m.field_text_invalid();
		case 'plate:taken':
			return m.field_plate_taken();
		case 'plate:too_long':
			return m.field_plate_too_long();
		case 'tank_capacity_l:out_of_range':
			return m.field_tank_out_of_range();
		case 'tank_capacity_l:too_many_decimals':
			return m.field_two_decimals();
		case 'purchase_odometer_km:out_of_range':
			return m.field_odometer_out_of_range();
		case 'purchase_odometer_km:too_many_decimals':
			return m.field_one_decimal();
		case 'purchase_date:out_of_range':
			return m.field_purchase_date_out_of_range();
		case 'default_language:unsupported':
			return m.field_language_unsupported();
		case 'station_name:invalid':
		case 'tags:invalid':
			return m.field_text_invalid();
		case 'odometer_km:out_of_range':
			return m.field_odometer_out_of_range();
		case 'trip_a_km:out_of_range':
		case 'trip_b_km:out_of_range':
			return m.field_trip_out_of_range();
		case 'trip_a_km:too_many_decimals':
		case 'trip_b_km:too_many_decimals':
		case 'odometer_km:too_many_decimals':
			return m.field_one_decimal();
		case 'occurred_at:required':
			return m.field_occurred_at_required();
		case 'occurred_at:out_of_range':
			return m.field_occurred_at_out_of_range();
		case 'tags:too_long':
			return m.field_tags_too_long();
		case 'tags:too_many':
			return m.field_tags_too_many();
	}
	switch (code) {
		case 'required':
			return m.field_required();
		case 'too_short':
			return m.field_password_too_short();
		case 'too_long':
			return field === 'password' || field.endsWith('_password')
				? m.field_password_too_long()
				: m.field_name_too_long();
		case 'invalid_number':
			return m.field_number_invalid();
		case 'not_positive':
			return m.field_not_positive();
		case 'too_many_decimals':
			return m.field_too_many_decimals();
		case 'too_large':
			return m.field_too_large();
		case 'coupon_too_large':
			return m.field_coupon_too_large();
		case 'fx_rate_required':
			return m.field_fx_rate_required();
		case 'too_common':
			return m.field_password_too_common();
		case 'same_as_username':
			return m.field_password_same_as_username();
		default:
			return m.field_invalid();
	}
}
