<script lang="ts">
	import type { AdminUserInfo } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { handle } from '#lib/person.ts';
	import { initials } from '#lib/sharing/people.ts';
	import { Avatar, StatusPill } from '#lib/ui/index.ts';

	/** The users on the desktop: one row each, which opens the user in the sheet beside the table. */
	interface Props {
		users: AdminUserInfo[];
		/** The signed-in admin. */
		me: string | undefined;
		openId: string | null;
		methods: (user: AdminUserInfo) => string;
		lastActive: (user: AdminUserInfo) => string;
		onopen: (id: string, row: HTMLElement) => void;
	}

	let { users, me, openId, methods, lastActive, onopen }: Props = $props();

	/** Too narrow for every column: how someone signs in and when they came last stands in the sheet. */
	let width = $state(0);
	const narrow = $derived(width > 0 && width < 560);

	/** The button in the row takes the focus, wherever the row was clicked. */
	function open(event: MouseEvent & { currentTarget: HTMLElement }, id: string) {
		const button = event.currentTarget.querySelector('button');
		if (button) onopen(id, button);
	}
</script>

<div class="card" bind:clientWidth={width}>
	<table>
		<thead>
			<tr>
				<th scope="col">{m.admin_name()}</th>
				<th scope="col" class={{ end: narrow }}>{m.admin_role()}</th>
				{#if !narrow}
					<th scope="col">{m.admin_methods()}</th>
					<th scope="col" class="end">{m.admin_last_active()}</th>
				{/if}
			</tr>
		</thead>
		<tbody>
			{#each users as user (user.id)}
				<!-- The keyboard has the button with the name; the rest of the row is the same target for the mouse. -->
				<tr class={{ open: user.id === openId }} onclick={(event) => open(event, user.id)}>
					<th scope="row">
						<button
							type="button"
							data-user={user.id}
							aria-haspopup="dialog"
							aria-current={user.id === openId ? 'true' : undefined}
							title={user.display_name}
						>
							<Avatar text={initials(user.display_name)} />
							<span class="names">
								<span class="name">
									{user.display_name}
									{#if user.id === me}<span class="you">{m.sharing_you()}</span>{/if}
								</span>
								{#if handle(user)}<span class="handle">{handle(user)}</span>{/if}
							</span>
						</button>
					</th>
					<td class={{ end: narrow }}>
						<span class="role">
							<StatusPill kind={user.is_admin ? 'strong' : 'value'}>
								{user.is_admin ? m.admin_role_admin() : m.admin_role_member()}
							</StatusPill>
							{#if user.disabled}
								<StatusPill kind="partial">{m.admin_status_disabled()}</StatusPill>
							{/if}
						</span>
					</td>
					{#if !narrow}
						<td>{methods(user)}</td>
						<td class="end">{lastActive(user)}</td>
					{/if}
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.card {
		overflow: hidden;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	th,
	td {
		height: 3.5rem;
		padding: var(--space-2) 0.625rem;
		border-top: 1px solid var(--separator);
		text-align: start;
		vertical-align: middle;
	}
	thead th {
		height: auto;
		padding-block: 0.625rem;
		border-top: 0;
		color: var(--text-secondary);
		font-size: var(--text-footnote);
		font-weight: 600;
	}
	/* The name takes the room that is left, and is cut when it needs more: the sheet has all of it. */
	th:first-child {
		width: 100%;
		max-width: 0;
		padding-inline-start: var(--space-4);
	}
	.end {
		padding-inline-end: var(--space-4);
		text-align: end;
		white-space: nowrap;
	}
	tbody tr {
		cursor: pointer;
	}
	tbody tr:hover {
		background: color-mix(in srgb, var(--tint) 45%, transparent);
	}
	tr.open,
	tbody tr.open:hover {
		background: var(--tint);
		box-shadow: inset 3px 0 0 var(--accent);
	}
	/* On the tint the pill would vanish. */
	tr.open :global(.pill.value) {
		background: var(--surface);
	}
	button {
		display: flex;
		align-items: center;
		gap: 0.625rem;
		width: 100%;
		min-height: var(--tap);
		padding: 0;
		border: 0;
		background: transparent;
		text-align: start;
		cursor: pointer;
	}
	/* The ring stands around the whole row, which is the target. */
	button:focus-visible {
		outline: none;
	}
	tr:has(button:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
	}
	.names {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.name,
	.handle {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.name {
		font-weight: 700;
	}
	.you {
		font-weight: 400;
		color: var(--text-secondary);
	}
	.handle {
		font-size: var(--text-footnote);
		font-weight: 400;
		color: var(--text-secondary);
	}
	.role {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.1875rem;
		/* A pill may break anywhere, so its column would shrink to one letter. */
		white-space: nowrap;
	}
</style>
