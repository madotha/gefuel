<script lang="ts">
	import { onMount } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import {
		api,
		type CreatedVehicleInvitation,
		type MemberRole,
		type VehicleInvitationInfo
	} from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { regionLocale } from '#lib/number.ts';
	import type { ResumeAction } from '#lib/sso/resume.ts';
	import QrCode from '#lib/totp/QrCode.svelte';
	import { Button, Icon, Notice } from '#lib/ui/index.ts';
	import { ServerAction } from './action.svelte.ts';
	import { linkRows } from './link.ts';
	import { roleName } from './people.ts';
	import RoleChoice from './RoleChoice.svelte';
	import RolePill from './RolePill.svelte';
	import StepUp from './StepUp.svelte';

	/** Inside the sheet: makes a link that gives access, shows it once, and lists the open ones. */
	interface Props {
		vehicle: string;
		vehicleName: string;
		/** The signed-in account. */
		user: string;
		/** What was chosen before the step-up went to the identity provider. */
		restored?: Extract<ResumeAction, { view: 'link' }>;
		/** The link is on the screen, or no longer. */
		onshown: (shown: boolean) => void;
	}

	let { vehicle, vehicleName, user, restored, onshown }: Props = $props();

	// svelte-ignore state_referenced_locally
	let role = $state<MemberRole>(restored?.role ?? 'member');
	/** In memory only, while the sheet is open: the server keeps just a hash of the token. */
	let created = $state.raw<CreatedVehicleInvitation | null>(null);
	let open = $state.raw<VehicleInvitationInfo[]>([]);
	let copied = $state(false);
	/** For the clipboard's refusal: the link can still be copied by hand. */
	let field = $state<HTMLInputElement>();

	const action = new ServerAction(async (failure) => {
		if (failure.kind === 'problem' && (failure.status === 403 || failure.status === 404)) {
			await refreshAll();
		}
		return false;
	});
	const listing = new ServerAction();

	const load = () =>
		listing.run(async () => {
			open = await api.vehicleInvitations(vehicle);
		});
	onMount(load);

	const date = (value: string) =>
		new Intl.DateTimeFormat(regionLocale(getLocale()), { dateStyle: 'medium' }).format(
			new Date(value)
		);

	const create = () =>
		action.run(async () => {
			created = await api.createVehicleInvitation(vehicle, role);
			copied = false;
			onshown(true);
			void load();
		});

	const revoke = (invitation: VehicleInvitationInfo) =>
		listing.run(async () => {
			try {
				await api.revokeVehicleInvitation(vehicle, invitation.id);
			} finally {
				// Refused: used or expired meanwhile. Either way the list is another one now.
				open = await api.vehicleInvitations(vehicle);
			}
			if (created?.id === invitation.id) {
				created = null;
				onshown(false);
			}
		});

	async function copy() {
		if (!created) return;
		try {
			await navigator.clipboard.writeText(created.link);
			copied = true;
		} catch {
			field?.focus();
			field?.select();
		}
	}

	async function share() {
		if (!created) return;
		try {
			await navigator.share({
				title: m.sharing_share_title({ vehicle: vehicleName }),
				url: created.link
			});
		} catch {
			// Cancelled, or not possible: the link is on the screen.
		}
	}
	const canShare = typeof navigator !== 'undefined' && typeof navigator.share === 'function';
</script>

{#if action.retry}
	<StepUp {action} keep={{ user, vehicle, action: { view: 'link', role } }} />
{:else}
	{#if created}
		<div class="link">
			<div class="code"><QrCode rows={linkRows(created.link)} label={m.sharing_qr_label()} /></div>
			<div class="about">
				<RolePill role={created.role} />
				<p>{m.sharing_link_valid({ date: date(created.expires_at) })}</p>
				<p class="small">{m.sharing_link_once()}</p>
			</div>
		</div>
		<input
			bind:this={field}
			class="address"
			aria-label={m.sharing_link()}
			value={created.link}
			readonly
			onfocus={(event) => event.currentTarget.select()}
		/>
		<div class="buttons">
			<Button size="large" onclick={copy}>
				<Icon name={copied ? 'check' : 'copy'} size={20} weight={2.4} />
				{copied ? m.sharing_copied() : m.sharing_copy()}
			</Button>
			{#if canShare}
				<Button variant="tinted" size="large" onclick={share}>
					<Icon name="share" size={20} weight={2.4} />
					{m.sharing_share()}
				</Button>
			{/if}
		</div>
		<p class="visually-hidden" role="status">{copied ? m.sharing_copied() : ''}</p>
	{:else}
		<RoleChoice bind:role />
		<p>{m.sharing_link_explained()}</p>
		{#if action.message}<Notice>{action.message}</Notice>{/if}
		<Button size="large" disabled={action.busy} onclick={create}>
			<Icon name="link" size={20} weight={2.4} />
			{m.sharing_create_link()}
		</Button>
	{/if}

	{#if listing.message}<Notice>{listing.message}</Notice>{/if}
	{#if open.length > 0}
		<h3 id="open-links">{m.sharing_open_links()}</h3>
		<ul aria-labelledby="open-links">
			{#each open as invitation (invitation.id)}
				<li>
					<span class="text">
						<span class="role">{roleName(invitation.role)}</span>
						<span class="until">{m.sharing_link_until({ date: date(invitation.expires_at) })}</span>
					</span>
					<button
						type="button"
						disabled={listing.busy}
						aria-label={m.sharing_revoke_label({
							role: roleName(invitation.role),
							date: date(invitation.expires_at)
						})}
						onclick={() => revoke(invitation)}
					>
						{m.sharing_revoke()}
					</button>
				</li>
			{/each}
		</ul>
	{/if}
{/if}

<style>
	.link {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-3);
	}
	/* White with its quiet zone, also in dark mode: that is what cameras expect. */
	.code {
		flex: none;
		width: min(100%, 10rem);
		overflow: hidden;
		border-radius: var(--space-3);
		background: #ffffff;
	}
	.about {
		display: flex;
		flex: 1 1 8rem;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--space-2);
		min-width: 0;
		overflow-wrap: anywhere;
	}
	p {
		font-size: var(--text-callout);
	}
	.small {
		font-size: var(--text-footnote);
		color: var(--on-glass);
	}
	.address {
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font-family: var(--font-mono);
		font-size: var(--input-size);
		text-overflow: ellipsis;
	}
	.buttons {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 8rem), 1fr));
		gap: var(--space-3);
	}
	.buttons > :global(button) {
		padding-inline: var(--space-3);
	}
	h3 {
		margin: var(--space-2) 0 0;
		font-size: var(--text-body);
		font-weight: 800;
	}
	ul {
		margin: 0;
		padding: 0;
		border-radius: var(--radius);
		background: var(--card-sheet);
		list-style: none;
	}
	li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-2);
		min-height: 3.5rem;
		padding: var(--space-1) var(--space-1) var(--space-1) var(--space-4);
	}
	li + li {
		border-top: 0.5px solid var(--separator);
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.role {
		font-weight: 600;
	}
	.until {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	li button {
		min-width: var(--tap);
		min-height: var(--tap);
		margin-inline-start: auto;
		padding: 0 var(--space-3);
		border: 0;
		border-radius: var(--radius-control);
		background: transparent;
		color: var(--danger);
		font-size: var(--text-callout);
		font-weight: 700;
		cursor: pointer;
	}
	li button:disabled {
		opacity: 0.45;
	}
</style>
