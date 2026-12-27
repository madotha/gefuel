<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		fieldErrors,
		redirectFor,
		type CreatedInvitation,
		type InvitationInfo,
		type LinkReturn
	} from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';

	interface Props {
		/** Where a step-up through the provider returns to. */
		returnTo: LinkReturn;
		/** Admins see everyone's invitations: show who created each. */
		showCreator?: boolean;
		/** The group around it has the title already. */
		titled?: boolean;
	}

	let { returnTo, showCreator = false, titled = false }: Props = $props();

	let open = $state<InvitationInfo[]>([]);
	let note = $state('');
	// The new link: shown once, the server keeps only a hash of its token.
	let created = $state<CreatedInvitation | null>(null);
	let copied = $state(false);
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');
	let errors = $state<Record<string, string>>({});
	// An action that waits for the step-up.
	let pending = $state<(() => Promise<void>) | null>(null);
	const dateFormat = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });

	async function load() {
		try {
			open = await api.invitations();
		} catch (caught) {
			await failed(caught);
		}
	}

	onMount(load);
	onPullRefresh(load);

	async function failed(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			return;
		}
		errors = fieldErrors(failure);
		message = errors.note ? '' : failureMessage(failure);
	}

	/** Runs `action`; a step-up refusal asks to confirm first and runs it again. */
	async function withStepUp(action: () => Promise<void>) {
		busy = true;
		message = notice = '';
		errors = {};
		try {
			await action();
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				pending = async () => {
					pending = null;
					await withStepUp(action);
				};
				return;
			}
			await failed(caught);
		} finally {
			busy = false;
		}
	}

	async function create(event: SubmitEvent) {
		event.preventDefault();
		copied = false;
		await withStepUp(async () => {
			created = await api.createInvitation(note);
			note = '';
			await load();
		});
	}

	async function revoke(invitation: InvitationInfo) {
		await withStepUp(async () => {
			await api.revokeInvitation(invitation.id);
			if (created?.id === invitation.id) created = null;
			notice = m.invitations_revoked();
			await load();
		});
	}

	async function copy() {
		if (!created) return;
		try {
			await navigator.clipboard.writeText(created.link);
			copied = true;
		} catch {
			// No clipboard (permission, old browser): the link is on screen to copy by hand.
		}
	}

	async function share() {
		if (!created) return;
		try {
			await navigator.share({ title: m.invitations_share_title(), url: created.link });
		} catch {
			// Cancelled, or not possible: the link is on screen.
		}
	}

	const canShare = typeof navigator !== 'undefined' && typeof navigator.share === 'function';
</script>

<form onsubmit={create}>
	<ListGroup
		id="invite"
		header={titled ? undefined : m.invitations_section()}
		footer={m.invitations_intro()}
	>
		<Cell>
			<TextField
				label={m.invitations_note()}
				bind:value={note}
				hint={m.invitations_note_hint()}
				error={errors.note ? fieldMessage('note', errors.note) : undefined}
				maxlength={100}
			/>
		</Cell>
	</ListGroup>
	{#if !pending}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.invitations_create()}</Button>
		</div>
	{/if}
</form>

{#if pending}
	<Reauthenticate {returnTo} ondone={pending} oncancel={() => (pending = null)} />
{/if}

{#if created}
	<ListGroup
		header={m.invitations_link_section()}
		footer={m.invitations_link_hint({ date: dateFormat.format(new Date(created.expires_at)) })}
	>
		<Cell>
			<TextField label={m.invitations_link()} value={created.link} readonly />
		</Cell>
	</ListGroup>
	<div class="actions">
		<Button variant="tinted" onclick={copy}>{m.invitations_copy()}</Button>
		{#if canShare}
			<Button variant="tinted" onclick={share}>{m.invitations_share()}</Button>
		{/if}
	</div>
	{#if copied}<Notice tone="info">{m.totp_copied()}</Notice>{/if}
{/if}

{#if notice}<Notice tone="info">{notice}</Notice>{/if}
{#if message}<Notice>{message}</Notice>{/if}

<ListGroup id="open-invitations" header={m.invitations_open_section()}>
	{#each open as invitation (invitation.id)}
		<Cell>
			<div class="invitation">
				<span class="note">{invitation.note ?? m.invitations_no_note()}</span>
				<span class="meta">
					{showCreator
						? m.invitations_meta_by({
								username: invitation.created_by_username,
								date: dateFormat.format(new Date(invitation.expires_at))
							})
						: m.invitations_meta({ date: dateFormat.format(new Date(invitation.expires_at)) })}
				</span>
			</div>
			<Button
				variant="tinted"
				onclick={() => revoke(invitation)}
				disabled={busy}
				aria-label={m.invitations_revoke_label({
					note: invitation.note ?? m.invitations_no_note()
				})}
			>
				{m.invitations_revoke()}
			</Button>
		</Cell>
	{:else}
		<Cell label={m.invitations_none()} />
	{/each}
</ListGroup>

<style>
	.invitation {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}
	.note {
		overflow-wrap: anywhere;
	}
	.meta {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
