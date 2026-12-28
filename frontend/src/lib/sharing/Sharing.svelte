<script lang="ts">
	import { onMount, tick, untrack } from 'svelte';
	import { afterNavigate, goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import {
		api,
		failureOf,
		redirectFor,
		type Me,
		type MemberInfo,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { resume, type ResumeAction } from '#lib/sso/resume.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, desktop, Icon, ListGroup, Notice, Sheet } from '#lib/ui/index.ts';
	import { ownChange } from '#lib/vehicles/access.ts';
	import { isArchived } from '#lib/vehicles/vehicles.ts';
	import { ServerAction } from './action.svelte.ts';
	import AddPerson from './AddPerson.svelte';
	import MemberAccess, { type MemberStep } from './MemberAccess.svelte';
	import { peopleOf } from './people.ts';
	import PersonRow from './PersonRow.svelte';
	import ShareLink from './ShareLink.svelte';

	/**
	 * "Shared with" on a vehicle's page: everyone with access, and for the owner the ways to change that. Each sheet is
	 * a history entry of its own, so the back gesture closes it.
	 */
	interface Props {
		vehicle: Vehicle;
		me: Me;
		/** The user gave up their access: the caller leaves the page. */
		onleft: (text: string) => Promise<void>;
	}

	let { vehicle, me, onleft }: Props = $props();

	const owner = $derived(vehicle.role === 'owner');
	/** Nobody new, and no other roles; taking somebody out and leaving still work. */
	const archived = $derived(isArchived(vehicle));
	/** The owner has a way to share, as the admin has set it. */
	const canShare = $derived(owner && !archived && (me.share_from_list || me.share_by_link));
	let members = $state.raw<MemberInfo[] | null>(null);
	let problem = $state('');
	let request = 0;

	const people = $derived(peopleOf(vehicle, me, members ?? []));

	async function load(id: string) {
		request += 1;
		const mine = request;
		try {
			const answer = await api.members(id);
			if (mine !== request) return;
			members = answer;
			problem = '';
		} catch (caught) {
			if (mine !== request) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			// No access any more: the page says so as soon as the vehicle is gone from the list.
			else if (failure.kind === 'problem' && failure.status === 404) await refreshAll();
			else problem = failureMessage(failure);
		}
	}

	// `vehicle` is a new object after every refresh of the page's data, so this also runs then.
	$effect(() => {
		void load(vehicle.id);
		return () => {
			request += 1;
		};
	});

	// ---- Sheets ----

	const open = $derived(page.state.sharing);
	const member = $derived(
		open?.view === 'member' ? (members?.find((other) => other.user_id === open.user) ?? null) : null
	);
	/** Only what the role allows; the server decides anyway. */
	const shown = $derived(
		open === undefined
			? null
			: open.view === 'leave'
				? owner
					? null
					: open.view
				: !owner || (open.view === 'member' ? member === null : archived)
					? null
					: open.view
	);

	let step = $state<MemberStep>('edit');
	let linkShown = $state(false);
	let opener = $state<HTMLElement | null>(null);
	let section: HTMLElement;
	/** What the step-up at the identity provider interrupted, and how it went. */
	let restored = $state.raw<ResumeAction | null>(null);
	let confirmed = $state('');
	let refused = $state('');

	const title = $derived.by(() => {
		if (shown === 'add') return m.sharing_add();
		if (shown === 'link') return linkShown ? m.sharing_link_title() : m.sharing_create_link();
		if (shown === 'leave') return m.sharing_leave_title({ vehicle: vehicle.name });
		const name = member?.display_name ?? '';
		if (step === 'remove') return m.sharing_remove_title({ name });
		if (step === 'transfer') return m.sharing_transfer_question({ name });
		return m.sharing_member_title();
	});

	function show(view: NonNullable<typeof open>, button: HTMLElement | null = null) {
		opener = button;
		step = 'edit';
		linkShown = false;
		restored = null;
		confirmed = refused = '';
		leaving.reset();
		pushState('', { ...page.state, sharing: view });
	}

	/** Resolves when the page's own history entry is the current one again. */
	function close(): Promise<void> {
		if (page.state.sharing === undefined) return Promise.resolve();
		return new Promise((done) => {
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.back();
		});
	}

	let closing = false;
	/** Escape and a tap at the same time must not go back twice. */
	async function dismiss() {
		if (closing) return;
		closing = true;
		await close();
		closing = false;
	}

	/** Another question in the same sheet: its title is read out, like the title of a new one. */
	async function goStep(to: MemberStep) {
		step = to;
		confirmed = refused = '';
		await tick();
		section.querySelector<HTMLElement>('dialog h2')?.focus();
	}

	/** Closes the sheet and says what happened. */
	async function finish(text: string) {
		await close();
		toast.show({ text });
	}

	async function added(person: MemberInfo) {
		await finish(m.sharing_added({ name: person.display_name }));
		await load(vehicle.id);
	}

	const changed = (person: MemberInfo) => {
		members = members?.map((other) => (other.user_id === person.user_id ? person : other)) ?? null;
	};

	async function removed() {
		const name = member?.display_name ?? '';
		await finish(m.sharing_removed({ name }));
		await load(vehicle.id);
		await tick();
		// The row that had the focus is gone.
		const heading = section.querySelector<HTMLElement>('h2');
		if (heading && !document.activeElement?.closest('main')) {
			heading.tabIndex = -1;
			heading.focus({ preventScroll: true });
		}
	}

	async function transferred() {
		const name = member?.display_name ?? '';
		await finish(m.sharing_transferred({ name, vehicle: vehicle.name }));
		await refreshAll();
	}

	async function stale() {
		const name = member?.display_name ?? '';
		await close();
		// Loads the members too.
		await refreshAll();
		toast.show({ text: m.sharing_member_stale({ name }) });
	}

	const leaving: ServerAction = new ServerAction(async (failure) => {
		if (failure.kind !== 'problem') return false;
		if (failure.code === 'not_found') {
			// Removed meanwhile, or an earlier answer was lost: it is what was asked for.
			await left();
			return true;
		}
		if (failure.code === 'owner_cannot_leave') await refreshAll();
		return false;
	});
	const leave = () =>
		leaving.run(async () => {
			await ownChange.during(vehicle.id, () => api.leaveVehicle(vehicle.id));
			await left();
		});
	const left = () => onleft(m.sharing_left({ vehicle: vehicle.name }));

	// Back from the identity provider: the sheet opens again with what was chosen. Nothing happens by itself.
	afterNavigate(({ type }) => {
		if (type !== 'enter') return;
		const kept = resume.peek();
		if (kept === null || kept.user !== me.id || kept.vehicle !== untrack(() => vehicle.id)) return;
		resume.drop();
		const action = kept.action;
		if (action.view === 'switch' || !untrack(() => owner && !archived)) return;
		const error = page.url.searchParams.get('oidc_error');
		if (action.view === 'transfer') show({ view: 'member', user: action.person });
		else show({ view: action.view });
		step = action.view === 'transfer' ? 'transfer' : 'edit';
		restored = action;
		if (error) refused = oidcErrorMessage(error);
		else confirmed = m.sso_reauthenticated_notice();
	});

	onMount(() => {
		const refresh = () => {
			if (document.visibilityState === 'visible') void load(vehicle.id);
		};
		document.addEventListener('visibilitychange', refresh);
		return () => document.removeEventListener('visibilitychange', refresh);
	});

	const footer = $derived.by(() => {
		if (members === null) return undefined;
		if (!owner) return m.sharing_only_owner({ name: vehicle.owner_display_name });
		if (members.length > 0) return m.sharing_all_see();
		return canShare ? m.sharing_nobody_yet() : m.sharing_nobody();
	});
</script>

{#snippet ways()}
	{#if me.share_from_list}
		<Button
			size={desktop.current ? 'normal' : 'large'}
			aria-haspopup="dialog"
			onclick={(event) => show({ view: 'add' }, event.currentTarget)}
		>
			<Icon name="user-plus" size={20} weight={2.4} />
			{m.sharing_add()}
		</Button>
	{/if}
	{#if me.share_by_link}
		<Button
			variant={me.share_from_list ? 'tinted' : 'filled'}
			size={desktop.current ? 'normal' : 'large'}
			aria-haspopup="dialog"
			onclick={(event) => show({ view: 'link' }, event.currentTarget)}
		>
			<Icon name="link" size={20} weight={2.4} />
			{m.sharing_create_link()}
		</Button>
	{/if}
{/snippet}

<div bind:this={section} class="sharing">
	<ListGroup
		header={m.sharing_title()}
		{footer}
		actions={desktop.current && canShare ? ways : undefined}
	>
		{#each people as person (person.id ?? 'owner')}
			<PersonRow
				{person}
				onclick={owner && !person.you && person.id !== null
					? (event) => show({ view: 'member', user: person.id as string }, event.currentTarget)
					: undefined}
			/>
		{/each}
	</ListGroup>
	{#if problem}
		<Notice>{m.sharing_load_failed({ reason: problem })}</Notice>
		<Button variant="tinted" onclick={() => load(vehicle.id)}>{m.action_retry()}</Button>
	{/if}

	{#if !owner}
		<div class="buttons">
			<Button
				variant="danger"
				size={desktop.current ? 'normal' : 'large'}
				onclick={(event) => show({ view: 'leave' }, event.currentTarget)}
			>
				{m.sharing_leave()}
			</Button>
			<p>{m.sharing_leave_hint()}</p>
		</div>
	{:else if canShare}
		{#if !desktop.current}<div class="buttons">
				{@render ways()}
			</div>{/if}
	{:else if !archived}
		<div class="off">
			<Icon name="info" size={20} />
			<p>{me.is_admin ? m.sharing_off_admin() : m.sharing_off()}</p>
		</div>
	{/if}

	<Sheet
		open={shown !== null}
		{title}
		closeLabel={m.action_close()}
		onclose={() => void dismiss()}
		returnFocus={opener}
	>
		{#if confirmed}<p class="confirmed" role="status">{confirmed}</p>{/if}
		{#if refused}<Notice>{refused}</Notice>{/if}
		{#if shown === 'add'}
			<AddPerson
				vehicle={vehicle.id}
				user={me.id}
				restored={restored?.view === 'add' ? restored : undefined}
				onadded={added}
			/>
		{:else if shown === 'link'}
			<ShareLink
				vehicle={vehicle.id}
				vehicleName={vehicle.name}
				user={me.id}
				restored={restored?.view === 'link' ? restored : undefined}
				onshown={(value) => {
					linkShown = value;
					confirmed = refused = '';
				}}
			/>
		{:else if shown === 'member' && member}
			{#key member.user_id}
				<MemberAccess
					vehicle={vehicle.id}
					user={me.id}
					{member}
					{archived}
					{step}
					onstep={goStep}
					onrole={changed}
					onremoved={removed}
					ontransferred={transferred}
					onstale={stale}
				/>
			{/key}
		{:else if shown === 'leave'}
			<p>{m.sharing_leave_text({ name: vehicle.owner_display_name })}</p>
			{#if leaving.message}<Notice>{leaving.message}</Notice>{/if}
			<Button variant="danger" size="large" disabled={leaving.busy} onclick={leave}>
				{m.sharing_leave()}
			</Button>
			<Button variant="tinted" size="large" onclick={() => void dismiss()}>
				{m.action_cancel()}
			</Button>
		{/if}
	</Sheet>
</div>

<style>
	.buttons {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	@media (min-width: 1100px) {
		.buttons {
			align-items: flex-start;
		}
	}
	.buttons > p {
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.off {
		display: flex;
		align-items: flex-start;
		gap: 0.625rem;
		padding: var(--space-3) var(--space-4);
		border-radius: var(--space-3);
		background: var(--tint);
		font-size: var(--text-callout);
	}
	.off > p {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.off :global(svg) {
		color: var(--accent-text);
	}
	.confirmed {
		font-size: var(--text-callout);
	}
</style>
