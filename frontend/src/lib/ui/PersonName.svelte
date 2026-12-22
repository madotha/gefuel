<script lang="ts">
	import { handle } from '../person.ts';

	interface Props {
		displayName: string;
		username: string;
		/** At the end of a row, as its value. */
		end?: boolean;
	}

	let { displayName, username, end = false }: Props = $props();

	const account = $derived(handle({ display_name: displayName, username }));
</script>

<span class={['person', { end }]}>
	<span>{displayName}</span>
	{#if account}<span class="account">{account}</span>{/if}
</span>

<style>
	.person {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.end {
		margin-inline-start: auto;
		color: var(--text-secondary);
		text-align: end;
	}
	.account {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
