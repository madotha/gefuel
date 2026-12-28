<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		type InvitationPreview,
		type Me,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { regionLocale } from '#lib/number.ts';
	import { stopLooking } from '#lib/vehicles/looking.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { initials, roleHint } from '#lib/sharing/people.ts';
	import RolePill from '#lib/sharing/RolePill.svelte';
	import { toast } from '#lib/toast.svelte.ts';
	import { Avatar, Button, Notice } from '#lib/ui/index.ts';
	import { pendingInvitation } from './pending.ts';

	/** A link to a vehicle: who shares it, with which role, and one tap to accept. */
	interface Props {
		token: string;
		preview: InvitationPreview;
		/** null: signed out. */
		me: Me | null;
		vehicles: Vehicle[] | null;
		instance: string;
		/** The link stopped working meanwhile. */
		oninvalid: () => void;
	}

	let { token, preview, me, vehicles, instance, oninvalid }: Props = $props();

	const name = $derived(preview.vehicle_name ?? m.vehicle_gone_title());
	const role = $derived(preview.role ?? 'member');
	const date = $derived(
		new Intl.DateTimeFormat(regionLocale(), { dateStyle: 'medium' }).format(
			new Date(preview.expires_at)
		)
	);

	let busy = $state(false);
	let message = $state('');
	/** Accepting makes no sense: the user has the vehicle already. */
	let has = $state<'owner' | 'member' | null>(null);

	// The refusal does not name the vehicle; the list of one's own vehicles does, unless two of them look the same.
	const vehicleHref = $derived.by(() => {
		const same = (vehicles ?? []).filter(
			(vehicle) =>
				vehicle.name === preview.vehicle_name && (vehicle.role === 'owner') === (has === 'owner')
		);
		return same.length === 1 ? resolve('/vehicles/[id]', { id: same[0].id }) : resolve('/vehicles');
	});

	/** The sign-in may load the page again (identity provider), so the tab keeps the token until then. */
	async function signIn() {
		pendingInvitation.keep(token);
		await goto(resolve('/login'), { invalidateAll: true });
	}

	async function accept() {
		if (busy) return;
		busy = true;
		message = '';
		try {
			const joined = await api.joinVehicle(token);
			toast.show({ text: m.join_done({ vehicle: name }) });
			// It may be the default vehicle now: the app shows that one.
			stopLooking();
			// In place of this page: "Back" must not lead to a link that is used up.
			await goto(resolve('/vehicles/[id]', { id: joined.vehicle_id }), {
				replaceState: true,
				invalidateAll: true
			});
		} catch (caught) {
			const failure = failureOf(caught);
			const code = failure.kind === 'problem' ? failure.code : '';
			if (failure.kind === 'unauthorized') await signIn();
			else if (code === 'invitation_invalid') oninvalid();
			else {
				if (code === 'own_vehicle') has = 'owner';
				if (code === 'already_member') has = 'member';
				message = failureMessage(failure);
			}
		} finally {
			busy = false;
		}
	}
</script>

<section class="card">
	<div class="who">
		<Avatar text={initials(preview.invited_by)} large />
		<p>{m.join_from({ name: preview.invited_by })}</p>
	</div>
	<h2>{name}</h2>
	<div class="role">
		<RolePill {role} />
		<p class="small">{roleHint(role)}</p>
	</div>
	<p class="small">{m.sharing_link_until({ date })}</p>
</section>

{#if message}<Notice tone={has ? 'info' : 'error'}>{message}</Notice>{/if}

{#if has}
	<Button size="large" href={vehicleHref}>{m.join_open_vehicle()}</Button>
{:else if me}
	<Button size="large" disabled={busy} onclick={accept}>{m.join_accept()}</Button>
	<p class="below">{m.join_signed_in({ name: me.display_name, username: me.username })}</p>
{:else}
	<p class="below">{m.join_sign_in_first()}</p>
	<Button size="large" onclick={signIn}>{m.login_submit()}</Button>
	<p class="below">{m.join_no_account({ name: preview.invited_by, instance })}</p>
{/if}

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin-bottom: var(--space-4);
		padding: var(--space-4);
		overflow-wrap: anywhere;
	}
	.who,
	.role {
		display: flex;
		align-items: center;
		gap: var(--space-2) var(--space-3);
	}
	.role {
		flex-wrap: wrap;
	}
	.who p {
		min-width: 0;
	}
	h2 {
		font-size: var(--text-title);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	.small {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.below {
		margin-block: var(--space-3);
		padding-inline: var(--space-1);
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
</style>
