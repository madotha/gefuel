<script lang="ts">
	import type { CostCategory } from '#lib/api/client.ts';
	import { Icon } from '#lib/ui/index.ts';
	import { categoryIcon, categoryName } from './categories.ts';

	/** What it was, one tap: the kinds as chips. Native radio buttons, so keyboard and screen readers work. */
	interface Props {
		label: string;
		kinds: readonly CostCategory[];
		value?: CostCategory | '';
		error?: string;
	}

	let { label, kinds, value = $bindable(''), error }: Props = $props();

	const id = $props.id();
</script>

<fieldset
	role="radiogroup"
	aria-invalid={error ? 'true' : undefined}
	aria-describedby={error ? `${id}-error` : undefined}
>
	<legend>{label}</legend>
	<div class="chips">
		{#each kinds as kind (kind)}
			<label>
				<input type="radio" name="{id}-kind" value={kind} bind:group={value} />
				<Icon name={categoryIcon(kind)} size={18} />
				<span>{categoryName(kind)}</span>
			</label>
		{/each}
	</div>
	{#if error}<p id="{id}-error">{error}</p>{/if}
</fieldset>

<style>
	fieldset {
		flex: 1;
		min-width: 0;
		margin: 0;
		padding: var(--space-2) 0 var(--space-1);
		border: 0;
	}
	legend {
		margin-bottom: var(--space-2);
		padding: 0;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	label {
		position: relative;
		display: inline-flex;
		align-items: center;
		gap: 0.375rem;
		min-width: var(--tap);
		max-width: 100%;
		min-height: var(--tap);
		padding: 0.25rem 0.875rem 0.25rem 0.625rem;
		border: 1px solid var(--outline);
		border-radius: min(var(--radius-pill), 1.75rem);
		font-size: var(--text-callout);
		font-weight: 600;
		overflow-wrap: anywhere;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	label span {
		min-width: 0;
	}
	/* The chosen one: filled and with a thicker edge, for eyes that do not see the colour. */
	label:has(input:checked) {
		border-color: var(--accent-text);
		background: var(--tint);
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px var(--accent-text);
		font-weight: 700;
	}
	label:has(input:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: 1px;
	}
	input {
		position: absolute;
		inset: 0;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}
	p {
		margin-top: var(--space-2);
		color: var(--danger);
		font-size: var(--text-footnote);
	}
</style>
