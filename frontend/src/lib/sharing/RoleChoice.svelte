<script lang="ts">
	import type { MemberRole } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { SegmentedControl } from '#lib/ui/index.ts';
	import { roleHint } from './people.ts';

	let { role = $bindable() }: { role: MemberRole } = $props();
</script>

<div>
	<SegmentedControl
		label={m.sharing_role()}
		quiet
		options={[
			{ value: 'member', label: m.vehicle_role_member() },
			{ value: 'read_only', label: m.vehicle_role_read_only() }
		]}
		bind:value={() => role, (value) => (role = value as MemberRole)}
	/>
	<p aria-live="polite">{roleHint(role)}</p>
</div>

<style>
	p {
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--on-glass);
	}
</style>
