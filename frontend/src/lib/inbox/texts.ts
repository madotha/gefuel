import type { InboxEntry } from '#lib/api/client.ts';
import { localDate } from '#lib/dashboard/view.ts';
import { categoryIcon } from '#lib/costs/categories.ts';
import { formatExact } from '#lib/history/stops.ts';
import { formatNumber } from '#lib/number.ts';
import { channelName } from '#lib/channels/name.ts';
import { m } from '#lib/paraglide/messages.js';
import { daysUntil } from '#lib/plans/dates.ts';
import { planTitle } from '#lib/plans/plans.ts';
import { dayText } from '#lib/plans/texts.ts';
import { deviceName } from '#lib/push/rules.ts';
import type { IconName } from '#lib/ui/icons.ts';

/** Where a tap on an entry leads. */
export type Target =
	| { to: 'plan'; vehicle: string; plan: string }
	| { to: 'cost'; cost: string }
	| { to: 'vehicle'; vehicle: string }
	| { to: 'keys' }
	| null;

export interface EntryText {
	icon: IconName;
	title: string;
	line: string;
	/** When it was said: "today", or the day. */
	day: string;
	target: Target;
	/** Done meanwhile: it stands back. */
	resolved: boolean;
}

const roleText = (role: InboxEntry['role']): string =>
	role === 'read_only' ? m.inbox_as_reader() : m.inbox_as_member();

/** An entry in words. The days are counted from today, not from when it was written: it is read later. */
export function entryText(entry: InboxEntry, today: string): EntryText {
	const at = localDate(new Date(entry.updated_at));
	const vehicle = entry.vehicle?.name ?? '';
	const id = entry.vehicle?.id ?? null;
	const text = (
		icon: IconName,
		title: string,
		line: string[],
		target: Target = null
	): EntryText => ({
		icon,
		title,
		line: line.filter(Boolean).join(' · '),
		day: at >= today ? m.inbox_today() : dayText(at, today),
		target,
		resolved: entry.resolved_at != null
	});
	const person = entry.person ?? m.inbox_somebody();
	const page: Target = id === null ? null : { to: 'vehicle', vehicle: id };
	switch (entry.kind) {
		case 'plan_due':
			return planText(entry, today, text);
		case 'cost_logged': {
			const amount = entry.cost?.amount
				? `${formatExact(entry.cost.amount)} ${entry.cost.currency ?? ''}`.trim()
				: '';
			return text(
				entry.plan ? categoryIcon(entry.plan.category) : 'coin',
				m.inbox_cost({ what: entry.plan ? planTitle(entry.plan) : m.nav_costs(), amount }),
				[
					vehicle,
					m.inbox_automatic({
						date: entry.due_date ? dayText(entry.due_date, today) : ''
					})
				],
				entry.cost ? { to: 'cost', cost: entry.cost.id } : null
			);
		}
		case 'access_granted':
			return text(
				'users',
				m.inbox_granted({ vehicle }),
				[roleText(entry.role), m.inbox_shared_by({ name: person })],
				page
			);
		case 'access_changed':
			return text(
				'users',
				m.inbox_changed({ vehicle }),
				[roleText(entry.role), m.inbox_changed_by({ name: person })],
				page
			);
		case 'access_removed':
			return text('users', m.inbox_removed({ vehicle }), [m.inbox_removed_text()]);
		case 'ownership_received':
			return text('swap', m.inbox_owner({ vehicle }), [m.inbox_owner_by({ name: person })], page);
		case 'member_joined':
			return text(
				'user-plus',
				m.inbox_joined({ name: person }),
				[vehicle, roleText(entry.role)],
				page
			);
		case 'member_left':
			return text('users', m.inbox_left({ name: person }), [vehicle], page);
		case 'vehicle_archived':
			return text(
				'box',
				m.inbox_archived({ vehicle }),
				[m.inbox_archived_by({ name: person })],
				page
			);
		case 'vehicle_reactivated':
			return text(
				'vehicle',
				m.inbox_reactivated({ vehicle }),
				[m.inbox_reactivated_by({ name: person })],
				page
			);
		case 'channel_added':
			return text(
				'bell',
				m.inbox_channel_added({ channel: entry.channel ? channelName(entry.channel) : '' }),
				[m.inbox_channel_added_text()]
			);
		case 'channel_stopped':
			if (entry.channel)
				return text('bell', m.inbox_channel_stopped({ channel: channelName(entry.channel) }), [
					m.inbox_channel_stopped_text()
				]);
			return text(
				'bell',
				m.inbox_push_stopped({ device: deviceName(entry.device) ?? m.push_device_unknown() }),
				[m.inbox_push_stopped_text()]
			);
		case 'key_expiring':
		case 'key_expired': {
			const name = entry.key?.name ?? '';
			const date = entry.key ? dayText(localDate(new Date(entry.key.expires_at)), today) : '';
			return entry.kind === 'key_expired'
				? text('link', m.inbox_key_expired({ name }), [m.inbox_key_expired_text()], { to: 'keys' })
				: text('link', m.inbox_key_expiring({ name }), [m.inbox_key_expiring_text({ date })], {
						to: 'keys'
					});
		}
		default:
			// A later server says something this app does not know yet.
			return text('info', m.inbox_other(), [vehicle], page);
	}
}

function planText(
	entry: InboxEntry,
	today: string,
	text: (icon: IconName, title: string, line: string[], target?: Target) => EntryText
): EntryText {
	const { plan, due_date: date, due_km: km, stage, subject } = entry;
	const vehicle = entry.vehicle?.name ?? '';
	const what = plan ? planTitle(plan) : m.plan_due_label();
	const icon = plan ? categoryIcon(plan.category) : 'calendar';
	const target: Target =
		plan?.id && entry.vehicle?.id ? { to: 'plan', vehicle: entry.vehicle.id, plan: plan.id } : null;
	if (entry.resolved_at != null) {
		const done = dayText(localDate(new Date(entry.resolved_at)), today);
		return text(icon, m.inbox_done({ what, date: done }), [vehicle], target);
	}
	const days = date ? daysUntil(date, today) : null;
	const day = date ? dayText(date, today) : '';
	if (subject === 'notice') {
		const title =
			days === null || days < 0
				? m.inbox_notice_over({ what })
				: days === 0
					? m.inbox_notice_today({ what })
					: days === 1
						? m.inbox_notice_tomorrow({ what })
						: m.inbox_notice({ what, count: String(days) });
		return text(icon, title, [vehicle, m.inbox_notice_line({ date: day })], target);
	}
	const at = km ? m.plan_at_km({ km: formatNumber(km) }) : '';
	if (days === null) {
		const title =
			stage === 'overdue'
				? m.inbox_overdue({ what })
				: stage === 'due'
					? m.inbox_due({ what })
					: m.inbox_soon({ what });
		return text(icon, title, [vehicle, at], target);
	}
	// By kilometres it can be due long before its date.
	if (days > 1 && km && stage !== 'early')
		return text(icon, m.inbox_due({ what }), [vehicle, at], target);
	const title =
		days < 0
			? m.inbox_overdue({ what })
			: days === 0
				? m.inbox_due_today({ what })
				: days === 1
					? m.inbox_due_tomorrow({ what })
					: m.inbox_due_in({ what, count: String(days) });
	const line = days < 0 ? m.plan_was_due({ date: day }) : m.inbox_on({ date: day });
	return text(icon, title, [vehicle, line], target);
}
