<script lang="ts">
	import { onMount } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import {
		api,
		failureOf,
		type MemberCandidate,
		type MemberCandidates,
		type MemberInfo,
		type MemberRole
	} from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import type { ResumeAction } from '#lib/sso/resume.ts';
	import { Avatar, Button, Icon, Notice } from '#lib/ui/index.ts';
	import { refusalText, ServerAction } from './action.svelte.ts';
	import { initials } from './people.ts';
	import RoleChoice from './RoleChoice.svelte';
	import { latestSearch } from './search.ts';
	import StepUp from './StepUp.svelte';

	/** Inside the sheet: finds one person among the accounts and gives them access. */
	interface Props {
		vehicle: string;
		/** The signed-in account. */
		user: string;
		/** What was chosen before the step-up went to the identity provider. */
		restored?: Extract<ResumeAction, { view: 'add' }>;
		onadded: (member: MemberInfo) => void | Promise<void>;
	}

	let { vehicle, user, restored, onadded }: Props = $props();

	// svelte-ignore state_referenced_locally
	const first = restored;
	let search = $state(first?.search ?? '');
	let role = $state<MemberRole>(first?.role ?? 'member');
	/** Nobody is chosen in advance: a tap too early must not give someone access. */
	let chosenId = $state(first?.person ?? '');
	let found = $state.raw<MemberCandidates | null>(null);
	let searchMessage = $state('');

	const chosen = $derived(found?.users.find((person) => person.user_id === chosenId));

	const action = new ServerAction(async (failure) => {
		if (failure.kind === 'validation') {
			// The account is gone or disabled: it is not in the next answer.
			searchNow();
			return m.field_user_unknown();
		}
		if (failure.kind !== 'problem') return false;
		if (failure.code === 'already_member') searchNow();
		// Switched off, handed over or deleted meanwhile: the page shows what is left.
		if (failure.status === 403 || failure.status === 404) await refreshAll();
		return false;
	});

	const searching = latestSearch(
		(text) => api.memberCandidates(vehicle, text),
		(answer) => {
			found = answer;
			searchMessage = '';
			// Someone who is not on the screen is not chosen either.
			if (!answer.users.some((person) => person.user_id === chosenId)) chosenId = '';
		},
		(caught) => (searchMessage = refusalText(failureOf(caught)))
	);
	const searchNow = () => searching.ask(search.trim(), true);

	onMount(() => {
		searchNow();
		return searching.stop;
	});

	const add = (person: MemberCandidate) =>
		action.run(async () => {
			await onadded(await api.addMember(vehicle, person.user_id, role));
		});

	const id = $props.id();
	const count = $derived.by(() => {
		if (found === null) return m.sharing_searching();
		if (found.more) return m.sharing_search_more({ count: String(found.users.length) });
		if (found.users.length === 0) {
			return search.trim() ? m.sharing_search_none() : m.sharing_nobody_left();
		}
		return found.users.length === 1
			? m.sharing_search_one()
			: m.sharing_search_count({ count: String(found.users.length) });
	});
</script>

{#if action.retry && chosen}
	<StepUp
		{action}
		keep={{ user, vehicle, action: { view: 'add', person: chosenId, search: search.trim(), role } }}
	/>
{:else}
	<label class="search">
		<Icon name="search" size={20} weight={2.2} />
		<span class="visually-hidden">{m.sharing_search()}</span>
		<input
			type="search"
			placeholder={m.sharing_search()}
			autocomplete="off"
			autocapitalize="none"
			spellcheck="false"
			enterkeyhint="search"
			maxlength={100}
			bind:value={search}
			oninput={() => searching.ask(search.trim())}
			onkeydown={(event) => {
				// Closes the on-screen keyboard; the list is up to date by itself.
				if (event.key === 'Enter' && !event.isComposing) event.currentTarget.blur();
			}}
		/>
	</label>
	{#if searchMessage}
		<Notice>{searchMessage}</Notice>
		<Button variant="outline" onclick={searchNow}>{m.action_retry()}</Button>
	{:else}
		<p class="count" role="status">{count}</p>
	{/if}

	{#if found && found.users.length > 0}
		<fieldset>
			<legend class="visually-hidden">{m.sharing_people()}</legend>
			{#each found.users as person (person.user_id)}
				<label class="person">
					<input type="radio" name="{id}-person" value={person.user_id} bind:group={chosenId} />
					<Avatar text={initials(person.display_name)} />
					<span class="text">
						<span class="name">{person.display_name}</span>
						{#if person.username}<span class="username">@{person.username}</span>{/if}
					</span>
					<span class="check"><Icon name="check" size={24} weight={3} /></span>
				</label>
			{/each}
		</fieldset>
	{/if}

	{#if found === null || found.users.length > 0}
		<RoleChoice bind:role />
	{/if}
	{#if action.message}<Notice>{action.message}</Notice>{/if}
	{#if found === null || found.users.length > 0}
		<Button
			size="large"
			disabled={!chosen || action.busy}
			onclick={() => {
				if (chosen) void add(chosen);
			}}
		>
			{chosen ? m.sharing_add_person({ name: chosen.display_name }) : m.sharing_choose_person()}
		</Button>
	{/if}
{/if}

<style>
	.search {
		display: flex;
		align-items: center;
		flex: none;
		gap: var(--space-2);
		min-height: var(--tap);
		padding-inline: var(--space-3);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text-secondary);
	}
	.search:focus-within {
		border-color: var(--focus);
		outline: 2px solid var(--focus);
	}
	.search input {
		appearance: none;
		flex: 1;
		min-width: 0;
		min-height: var(--tap);
		padding: 0;
		border: 0;
		outline: none;
		background: transparent;
		color: var(--text);
		font-size: var(--input-size);
	}
	.search input::placeholder {
		color: var(--text-secondary);
		opacity: 1;
	}
	.count {
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--on-glass);
	}
	/* A long list scrolls by itself, so the role and the button stay in view; it keeps room for two people. */
	fieldset {
		flex: none;
		min-width: 0;
		max-height: max(8.5rem, calc(var(--room, 88dvh) - 23rem));
		margin: 0;
		padding: 0;
		border: 0;
		border-radius: var(--radius);
		background: var(--card-sheet);
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	.person {
		position: relative;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-4);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.person + .person::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	.person:has(input:checked) {
		background: var(--tint);
	}
	.person:has(input:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
	}
	.person input {
		position: absolute;
		inset: 0;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}
	.text {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 600;
	}
	.username {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.check {
		display: flex;
		color: var(--accent-text);
		visibility: hidden;
	}
	.person:has(input:checked) .check {
		visibility: visible;
	}
</style>
