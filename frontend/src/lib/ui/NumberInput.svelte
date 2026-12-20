<script lang="ts">
	interface Props {
		/** Visible label; every input has one. */
		label: string;
		/** The text as typed. Parsing into a decimal type comes with the fuel-stop form. */
		value?: string;
		/** `decimal` for litres and prices, `numeric` for whole numbers such as the odometer. */
		mode?: 'decimal' | 'numeric';
		unit?: string;
		name?: string;
		enterkeyhint?: 'next' | 'done' | 'go' | 'send';
	}

	let {
		label,
		value = $bindable(''),
		mode = 'decimal',
		unit,
		name,
		enterkeyhint = 'next'
	}: Props = $props();

	const id = $props.id();
</script>

<!-- Never type="number": it rejects the decimal comma in some browsers and languages. -->
<div class="row">
	<label for={id}>{label}</label>
	<span class="field">
		<input
			{id}
			{name}
			type="text"
			inputmode={mode}
			{enterkeyhint}
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			bind:value
		/>
		{#if unit}<span class="unit" aria-hidden="true">{unit}</span>{/if}
	</span>
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		min-height: var(--tap);
		flex: 1;
	}
	label {
		flex: none;
	}
	.field {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		flex: 1;
		justify-content: flex-end;
	}
	input {
		width: 100%;
		max-width: 10rem;
		min-height: var(--tap);
		padding: 0;
		border: 0;
		background: transparent;
		text-align: end;
		font-size: var(--input-size);
		font-variant-numeric: tabular-nums;
	}
	input:focus-visible {
		box-shadow: none;
		outline: 2px solid var(--accent);
		outline-offset: 2px;
		border-radius: var(--space-1);
	}
	.unit {
		color: var(--text-secondary);
	}
</style>
