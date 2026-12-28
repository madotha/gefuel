<script lang="ts" module>
	/** The questions of the sheet are steps in it. */
	export type MemberStep = 'edit' | 'remove' | 'transfer';
</script>

<script lang="ts">
	import { untrack } from 'svelte';
	import { api, type MemberInfo, type MemberRole } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ownChange } from '#lib/vehicles/access.ts';
	import { Avatar, Button, Icon, Notice } from '#lib/ui/index.ts';
	import { ServerAction } from './action.svelte.ts';
	import { initials } from './people.ts';
	import RoleChoice from './RoleChoice.svelte';
	import StepUp from './StepUp.svelte';

	/** Inside the sheet: what the owner can do with one member. */
	interface Props {
		vehicle: string;
		/** The signed-in account. */
		user: string;
		member: MemberInfo;
		/** The vehicle is in the archive: they can only be taken out. */
		archived: boolean;
		step: MemberStep;
		onstep: (step: MemberStep) => void;
		onrole: (member: MemberInfo) => void;
		onremoved: () => void | Promise<void>;
		ontransferred: () => void | Promise<void>;
		/** The member, the vehicle or the right to change it is gone. */
		onstale: () => void | Promise<void>;
	}

	let {
		vehicle,
		user,
		member,
		archived,
		step,
		onstep,
		onrole,
		onremoved,
		ontransferred,
		onstale
	}: Props = $props();

	const name = $derived(member.display_name);

	const action = new ServerAction(async (failure) => {
		if (failure.kind === 'validation') {
			// Handing over to someone who is no member any more.
			await onstale();
			return true;
		}
		if (failure.kind !== 'problem') return false;
		if (failure.code === 'user_disabled') return m.sharing_transfer_disabled({ name });
		if (failure.code !== 'not_found' && failure.code !== 'forbidden') return false;
		await onstale();
		return true;
	});

	/** As tapped, until the server has answered. */
	let role = $state<MemberRole>(untrack(() => member.role));
	let saved = $state(false);

	const setRole = (wanted: MemberRole) => {
		if (action.busy || wanted === role) return;
		role = wanted;
		saved = false;
		void action
			.run(async () => {
				onrole(await api.setMemberRole(vehicle, member.user_id, wanted));
				saved = true;
			})
			.then(() => {
				if (!saved) role = member.role;
			});
	};

	const remove = () =>
		action.run(async () => {
			await api.removeMember(vehicle, member.user_id);
			await onremoved();
		});

	const transfer = () =>
		action.run(async () => {
			await ownChange.during(vehicle, () => api.transferVehicle(vehicle, member.user_id));
			await ontransferred();
		});

	/** What only the owner sees now and the new one then: null while nobody has asked, undefined when it cannot be told. */
	let hidden = $state.raw<{ contracts: number; dates: number } | null | undefined>(null);
	$effect(() => {
		if (step !== 'transfer') return;
		const on = vehicle;
		hidden = null;
		void api.plans(on).then(
			({ plans }) => {
				const own = plans.filter((plan) => plan.owner_only);
				const contracts = own.filter((plan) => plan.kind === 'contract').length;
				hidden = { contracts, dates: own.length - contracts };
			},
			() => (hidden = undefined)
		);
	});
	const warning = $derived.by(() => {
		if (hidden === null) return '';
		if (hidden === undefined) return m.sharing_transfer_plans_unknown({ name });
		const { contracts, dates } = hidden;
		if (contracts + dates === 0) return '';
		const what = [
			contracts === 1
				? m.contracts_one()
				: contracts > 1
					? m.contracts_count({ count: String(contracts) })
					: '',
			dates === 1 ? m.plans_one() : dates > 1 ? m.plans_count({ count: String(dates) }) : ''
		].filter(Boolean);
		return m.sharing_transfer_plans({ what: what.join(m.sharing_transfer_and()), name });
	});

	function go(to: MemberStep) {
		action.reset();
		saved = false;
		onstep(to);
	}
</script>

{#if action.retry}
	<StepUp
		{action}
		keep={{ user, vehicle, action: { view: 'transfer', person: member.user_id } }}
		oncancel={() => onstep('edit')}
	/>
{:else if step === 'remove'}
	<p>{m.sharing_remove_text({ name })}</p>
	{#if action.message}<Notice>{action.message}</Notice>{/if}
	<Button variant="danger" size="large" disabled={action.busy} onclick={remove}>
		{m.sharing_remove()}
	</Button>
	<Button variant="tinted" size="large" onclick={() => go('edit')}>{m.action_cancel()}</Button>
{:else if step === 'transfer' && !archived}
	<p>{m.sharing_transfer_confirm({ name })}</p>
	{#if warning}<Notice tone="warning">{warning}</Notice>{/if}
	{#if action.message}<Notice>{action.message}</Notice>{/if}
	<!-- Not before it is known what else goes along. -->
	<Button size="large" disabled={action.busy || hidden === null} onclick={transfer}>
		{m.sharing_transfer_submit()}
	</Button>
	<Button variant="tinted" size="large" onclick={() => go('edit')}>{m.action_cancel()}</Button>
{:else}
	<div class="person">
		<Avatar text={initials(name)} large />
		<span>{name}</span>
	</div>
	{#if !archived}<RoleChoice bind:role={() => role, setRole} />{/if}
	<p class="visually-hidden" role="status">{saved ? m.sharing_role_saved() : ''}</p>
	{#if action.message}<Notice>{action.message}</Notice>{/if}
	<Button variant="danger" size="large" onclick={() => go('remove')}>
		{m.sharing_remove_open()}
	</Button>
	{#if !archived}<section>
			<h3>{m.sharing_transfer_title()}</h3>
			<p>{m.sharing_transfer_text({ name })}</p>
			<Button variant="outline" size="large" onclick={() => go('transfer')}>
				<Icon name="swap" size={20} weight={2.4} />
				{m.sharing_transfer({ name })}
			</Button>
			<p class="small">{m.sharing_transfer_asks()}</p>
		</section>{/if}
{/if}

<style>
	.person {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-width: 0;
		font-weight: 600;
	}
	.person > span {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	section {
		/* The outlined button stands on the sheet's glass. */
		--accent-text: var(--accent-text-glass);
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin-top: var(--space-2);
		padding-top: var(--space-4);
		border-top: 1px solid var(--outline);
	}
	h3 {
		margin: 0;
		font-size: var(--text-body);
		font-weight: 800;
	}
	p {
		font-size: var(--text-callout);
		overflow-wrap: anywhere;
	}
	.small {
		font-size: var(--text-footnote);
		color: var(--on-glass);
	}
</style>
