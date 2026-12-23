<script lang="ts">
	import StatusPill from './StatusPill.svelte';

	interface Props {
		/** The stop's page. The caller passes a resolved address. */
		href: string;
		/** Amount paid, formatted, and its currency. */
		amount: string;
		currency: string;
		/** Second line, left: litres and price per litre. */
		detail: string;
		date: string;
		/** One pill: the consumption, "partial fill", "not synced yet", or "check". */
		status?: { kind: 'value' | 'partial' | 'pending' | 'attention'; text: string };
	}

	let { href, amount, currency, detail, date, status }: Props = $props();
</script>

<li>
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a {href}>
		<span class="line">
			<span class="number amount">{amount} <span class="currency">{currency}</span></span>
			{#if status}<StatusPill kind={status.kind}>{status.text}</StatusPill>{/if}
		</span>
		<span class="line small"><span>{detail}</span><span>{date}</span></span>
	</a>
</li>

<style>
	li {
		position: relative;
	}
	li:not(:first-child)::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	a {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		padding: var(--space-3) var(--space-4);
		color: var(--text);
		text-decoration: none;
	}
	a:active {
		background: var(--tint);
	}
	a:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	.amount {
		font-size: var(--number-row);
	}
	.currency {
		font-family: var(--font);
		font-size: 0.875rem;
		font-weight: 600;
		letter-spacing: 0;
		color: var(--text-secondary);
	}
	.small {
		font-size: 0.875rem;
		color: var(--text-secondary);
		font-variant-numeric: tabular-nums;
	}
</style>
